mod codec;
mod consume;
mod delta;
mod edit;
mod manifest;
mod output;
mod protection;
mod random;
mod recovery;
mod search;
mod semantic;
mod shared;
mod snapshots;
mod split;
mod writer;

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;

use codec::BlockDecoder;
use manifest::{ArchivedFile, Chunk, Entry, MAX_MANIFEST, Manifest};
use protection::{DRIFT, Outcome, chunk_positions, contiguous, recover};

use crate::profile::{self, Phase};
use crate::progress;
use crate::{MAX_INPUT, protected_len};

pub use codec::{Dictionary, Domain, RoutingStats};
pub use consume::{
    ConsumeOptions, RESERVE as CONSUME_RESERVE, Space, journal_path, pending_destination, space,
    unpack_consuming,
};
#[cfg(any(
    windows,
    target_os = "linux",
    all(target_os = "macos", feature = "macfuse")
))]
pub(crate) use edit::{MOUNT_FILE_LIMIT, MountEdit, MountedContent, MountedEntry, mounted_path};
pub use edit::{patch_entry, replace_entry};
pub use protection::{GroupHealth, GroupState};
pub use random::RandomReader;
pub use recovery::{FileHealth, NamedGroup, SalvageReport, Verification};
pub use search::{TextHit, TextSearch};
pub use semantic::SemanticHit;
pub use snapshots::{Snapshot, SnapshotAdded, add_snapshot, open_snapshot};
pub use split::Protection;
pub use writer::{
    Container, PackOptions, PackStats, pack_items_with_options, pack_path,
    pack_path_with_dictionary, pack_path_with_options,
};

pub const HEADER: &[u8; 6] = b"HOLO\x00\x05";
const INDEX_HEADER: &[u8; 6] = b"HOLO\x00\x06";
const CODEC_HEADER: &[u8; 6] = b"HOLO\x00\x04";
const INTERLEAVED_HEADER: &[u8; 6] = b"HOLO\x00\x03";
const LEGACY_HEADER: &[u8; 6] = b"HOLO\x00\x02";
const CHUNK_MIN: usize = 4 * 1024;
const CHUNK_AVG: usize = 16 * 1024;
const CHUNK_MAX: usize = 64 * 1024;
const FOOTER_SIZE: usize = 50;

pub struct Archive<R> {
    source: R,
    end: u64,
    interleaved: bool,
    shared: Option<shared::Layout>,
    /// Layout of a format 0.7 archive, which keeps data, metadata and parity apart.
    split: Option<split::Layout>,
    header_intact: bool,
    metadata_health: Vec<NamedGroup>,
    manifest: Manifest,
    canonical: Vec<u8>,
    footer: Vec<u8>,
    index_offset: u64,
    decoder: BlockDecoder,
}

pub struct EntryInfo<'a> {
    pub path: &'a str,
    pub size: Option<u64>,
    /// Stored bytes, before protection, of the chunks this file uses first.
    ///
    /// Deduplicated chunks count once, on the first file that references them,
    /// so the values add up to the stored size of the whole archive.
    pub stored: Option<u64>,
    /// BLAKE3 digest of the file contents.
    pub hash: Option<&'a str>,
}

impl<R: Read + Seek> Archive<R> {
    pub fn open(source: R) -> io::Result<Self> {
        Self::open_with_dictionary_dir(source, None)
    }

    pub fn open_with_dictionary_dir(mut source: R, directory: Option<&Path>) -> io::Result<Self> {
        let _open = profile::scope(Phase::Open);
        let end = source.seek(SeekFrom::End(0))?;
        if let Some((opened, committed_end)) = split::generations::open(&mut source, end)? {
            return Self::from_split(source, committed_end, opened, directory);
        }
        if split::detect(&mut source, end)? {
            let opened = split::open(&mut source, end)?;
            return Self::from_split(source, end, opened, directory);
        }
        let footer_guess = end
            .checked_sub(protected_len(FOOTER_SIZE) as u64)
            .ok_or_else(|| invalid("archive is missing its footer"))?;
        let expected_footer = |bytes: &[u8]| {
            if !bytes.starts_with(HEADER)
                && !bytes.starts_with(INDEX_HEADER)
                && !bytes.starts_with(CODEC_HEADER)
                && !bytes.starts_with(INTERLEAVED_HEADER)
                && !bytes.starts_with(LEGACY_HEADER)
            {
                return false;
            }
            let offset = u64::from_le_bytes(bytes[6..14].try_into().unwrap());
            let size = u32::from_le_bytes(bytes[14..18].try_into().unwrap()) as usize;
            (1..=MAX_MANIFEST).contains(&size)
                && offset >= HEADER.len() as u64
                && offset
                    .checked_add(manifest_span(size))
                    .is_some_and(|logical| {
                        let allowance = if bytes[5] == 6 {
                            protected_len(MAX_INPUT) as u64
                        } else {
                            0
                        };
                        logical <= footer_guess.saturating_add(DRIFT)
                            && footer_guess <= logical.saturating_add(allowance + DRIFT)
                    })
        };
        let (footer, footer_health) = recover(
            &mut source,
            end,
            &contiguous(footer_guess, FOOTER_SIZE),
            FOOTER_SIZE,
            None,
            expected_footer,
        )?
        .required("footer")?;
        let manifest_offset = u64::from_le_bytes(footer[6..14].try_into().unwrap());
        let manifest_size = u32::from_le_bytes(footer[14..18].try_into().unwrap()) as usize;
        let interleaved = matches!(footer[5], 3 | 4);

        let mut header = [0; HEADER.len()];
        source.rewind()?;
        source.read_exact(&mut header)?;
        let header_intact = header == footer[..HEADER.len()];

        let mut metadata_health = vec![NamedGroup {
            name: "footer".into(),
            health: footer_health,
            error: None,
        }];
        let mut canonical = Vec::with_capacity(manifest_size);
        let mut offset = manifest_offset;
        while canonical.len() < manifest_size {
            let size = (manifest_size - canonical.len()).min(MAX_INPUT);
            let name = format!("manifest:{}", metadata_health.len() - 1);
            let (bytes, health) = recover(
                &mut source,
                end,
                &contiguous(offset, size),
                size,
                None,
                |_| true,
            )?
            .required(&name)?;
            metadata_health.push(NamedGroup {
                name,
                health,
                error: None,
            });
            canonical.extend(bytes);
            offset += protected_len(size) as u64;
        }
        if blake3::hash(&canonical).as_bytes().as_slice() != &footer[18..] {
            return Err(invalid("manifest root hash mismatch"));
        }
        let manifest: Manifest =
            serde_json::from_slice(&canonical).map_err(|error| invalid(error.to_string()))?;
        manifest.validate(manifest_offset, footer[5])?;
        let index_offset = manifest_offset + manifest_span(manifest_size);
        let footer_offset = index_offset
            + manifest
                .index
                .as_ref()
                .map_or(0, |index| protected_len(index.size) as u64);
        if footer_offset.abs_diff(footer_guess) > DRIFT
            && !(manifest.index.is_some()
                && footer_guess >= index_offset.saturating_sub(DRIFT)
                && footer_guess < footer_offset)
        {
            return Err(invalid("index layout does not match the footer"));
        }
        if footer_offset != footer_guess {
            metadata_health[0].health.state = GroupState::Recovered;
        }
        if serde_json::to_vec(&manifest).map_err(io::Error::other)? != canonical {
            return Err(invalid("manifest is not canonical"));
        }
        let shared = manifest
            .protection_groups
            .as_deref()
            .map(|hashes| shared::Layout::new(&manifest.chunks, hashes, manifest_offset))
            .transpose()?;
        let decoder = BlockDecoder::new(manifest.dictionary.as_deref(), directory)?;
        Ok(Self {
            source,
            end,
            interleaved,
            shared,
            split: None,
            header_intact,
            metadata_health,
            manifest,
            canonical,
            footer,
            index_offset,
            decoder,
        })
    }

    pub fn dictionary_digest(&self) -> Option<&str> {
        self.manifest.dictionary.as_deref()
    }

    pub fn check_dictionary(&mut self) -> io::Result<()> {
        self.decoder.require_dictionary()
    }

    fn from_split(
        source: R,
        end: u64,
        opened: split::Opened,
        directory: Option<&Path>,
    ) -> io::Result<Self> {
        let decoder = BlockDecoder::new(opened.manifest.dictionary.as_deref(), directory)?;
        let magic = if opened.layout.is_generation() {
            split::generations::MAGIC
        } else {
            split::MAGIC
        };
        Ok(Self {
            source,
            end,
            interleaved: false,
            shared: None,
            split: Some(opened.layout),
            header_intact: opened.header_intact,
            metadata_health: vec![opened.metadata],
            manifest: opened.manifest,
            canonical: Vec::new(),
            footer: magic.to_vec(),
            index_offset: 0,
            decoder,
        })
    }

    pub fn entries(&self) -> impl Iterator<Item = EntryInfo<'_>> {
        let chunks = &self.manifest.chunks;
        let mut generation = self
            .split
            .as_ref()
            .filter(|layout| layout.is_generation())
            .map(|_| HashSet::new());
        self.manifest
            .entries
            .iter()
            .scan(0, move |next_chunk, entry| {
                let stored = entry.file.as_ref().map(|file| {
                    let mut stored = 0;
                    for &id in &file.chunks {
                        if let Some(seen) = &mut generation {
                            let mut next = Some(id);
                            while let Some(id) = next.filter(|&id| seen.insert(id)) {
                                stored += chunks[id].stored as u64;
                                next = chunks[id].base;
                            }
                            continue;
                        }
                        if id == *next_chunk {
                            stored += chunks[id].stored as u64;
                            *next_chunk += 1;
                        }
                    }
                    stored
                });
                Some(EntryInfo {
                    path: &entry.path,
                    size: entry.file.as_ref().map(|file| file.size),
                    stored,
                    hash: entry
                        .file
                        .as_ref()
                        .map(|file| file.hash.as_str())
                        .filter(|hash| !hash.is_empty()),
                })
            })
    }

    /// Container version from the protected footer, such as 5 for format 0.5.
    pub fn format_version(&self) -> u8 {
        self.footer[5]
    }

    /// Whether the archive was packed from a folder rather than a single file.
    pub fn is_folder(&self) -> bool {
        self.manifest.folder
    }

    pub fn has_semantic_index(&self) -> bool {
        self.manifest.index.is_some()
            || self
                .split
                .as_ref()
                .is_some_and(|layout| layout.index.is_some())
    }

    /// The profile declared by a split-format archive. Earlier formats use fixed protection.
    pub fn protection(&self) -> Option<Protection> {
        self.split
            .as_ref()
            .map_or(Some(Protection::High), |layout| {
                layout.geometry.protection()
            })
    }

    pub fn extract(&mut self, destination: &Path) -> io::Result<()> {
        if self.manifest.folder {
            return self.extract_directory(destination);
        }
        let (manifest, reader) = self.parts();
        let file = manifest.entries[0].file.as_ref().unwrap();
        write_file(reader, file, destination)
    }

    /// Extract into a new directory, preserving the entry name for single-file archives.
    pub fn extract_directory(&mut self, destination: &Path) -> io::Result<()> {
        let (manifest, mut reader) = self.parts();
        plan_files(
            manifest
                .entries
                .iter()
                .filter_map(|entry| entry.file.as_ref()),
        );
        let staging = stage_directory(destination)?;
        restore_tree(&mut reader, staging.path(), &manifest.entries, |_| true)?;
        publish_directory(staging, destination)
    }

    pub fn extract_file(&mut self, name: &str, destination: &Path) -> io::Result<()> {
        let (manifest, reader) = self.parts();
        write_file(reader, find_file(manifest, name)?, destination)
    }

    /// Read entry bytes at a logical offset, verifying each touched chunk.
    ///
    /// The caller bounds the result with its buffer and can cancel between calls.
    /// At or beyond EOF, returns zero. An error may leave the buffer partially filled.
    /// Use full extraction or verification to check the whole-file digest.
    pub fn read_range(&mut self, name: &str, offset: u64, output: &mut [u8]) -> io::Result<usize> {
        self.read_range_until(name, offset, output, || false)
    }

    /// Like read_range, checking for cancellation before reading each chunk.
    pub fn read_range_until(
        &mut self,
        name: &str,
        offset: u64,
        output: &mut [u8],
        mut cancelled: impl FnMut() -> bool,
    ) -> io::Result<usize> {
        let (manifest, mut reader) = self.parts();
        // Previews stay within the capsules they touch.
        reader.read_ahead = false;
        let file = find_file(manifest, name)?;
        if output.is_empty() || offset >= file.size {
            return Ok(0);
        }

        let mut skip = offset;
        let mut written = 0;
        for &id in &file.chunks {
            let size = reader.chunks[id].size as u64;
            if skip >= size {
                skip -= size;
                continue;
            }
            if cancelled() {
                return Err(io::Error::new(
                    ErrorKind::Interrupted,
                    "range read cancelled",
                ));
            }
            let chunk = reader.decoded_chunk(id)?;
            let tail = &chunk[skip as usize..];
            let count = tail.len().min(output.len() - written);
            output[written..written + count].copy_from_slice(&tail[..count]);
            written += count;
            if written == output.len() {
                break;
            }
            skip = 0;
        }
        Ok(written)
    }

    fn parts(&mut self) -> (&Manifest, ChunkReader<'_, R>) {
        (
            &self.manifest,
            ChunkReader {
                source: &mut self.source,
                end: self.end,
                interleaved: self.interleaved,
                shared: self.shared.as_ref(),
                reads: shared::Reads::default(),
                split: self.split.as_ref(),
                split_reads: split::Reads::default(),
                delta: None,
                bases: Bases::default(),
                read_ahead: true,
                highest: None,
                chunks: &self.manifest.chunks,
                decoder: &mut self.decoder,
            },
        )
    }
}

fn find_file<'a>(manifest: &'a Manifest, name: &str) -> io::Result<&'a ArchivedFile> {
    manifest
        .entries
        .iter()
        .find(|entry| entry.path == name)
        .and_then(|entry| entry.file.as_ref())
        .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "no file with that archive path"))
}

/// Restore directories and the selected files under `root`, flushing every file before returning.
///
/// Each file is verified on this thread before an output worker writes it, so a digest mismatch
/// stops the restore before the file reaches the staging directory.
fn restore_tree<R: Read + Seek>(
    reader: &mut ChunkReader<'_, R>,
    root: &Path,
    entries: &[Entry],
    mut include: impl FnMut(&Entry) -> bool,
) -> io::Result<()> {
    output::with_outputs(|outputs| {
        for entry in entries {
            let path = root.join(&entry.path);
            let Some(file) = &entry.file else {
                profile::time(Phase::OutputCreate, || fs::create_dir(&path))?;
                continue;
            };
            if !include(entry) {
                continue;
            }
            if file.size <= output::IN_MEMORY {
                let mut bytes = Vec::with_capacity(file.size as usize);
                reader.decode(file, &mut bytes)?;
                outputs.write(path, bytes)?;
            } else {
                let mut output = profile::time(Phase::OutputCreate, || File::create_new(&path))?;
                reader.decode(file, progress::Counted(&mut output))?;
                outputs.sync(output)?;
            }
        }
        Ok(())
    })
}

/// Expect these files in the progress counters.
fn plan_files<'a>(files: impl Iterator<Item = &'a ArchivedFile>) {
    let (bytes, count) = files.fold((0, 0), |(bytes, count), file| {
        (bytes + file.size, count + 1)
    });
    progress::plan(bytes, count);
}

fn manifest_span(size: usize) -> u64 {
    let segments = size.div_ceil(MAX_INPUT);
    let tail = size - (segments - 1) * MAX_INPUT;
    ((segments - 1) * protected_len(MAX_INPUT) + protected_len(tail)) as u64
}

fn write_file<R: Read + Seek>(
    mut reader: ChunkReader<'_, R>,
    file: &ArchivedFile,
    destination: &Path,
) -> io::Result<()> {
    require_new(destination)?;
    plan_files(std::iter::once(file));
    let mut staging = profile::time(Phase::OutputCreate, || {
        tempfile::NamedTempFile::new_in(parent(destination))
    })?;
    reader.decode(file, progress::Counted(staging.as_file_mut()))?;
    publish_file(staging, destination)?;
    progress::file_done();
    Ok(())
}

struct ChunkReader<'a, R> {
    source: &'a mut R,
    end: u64,
    interleaved: bool,
    shared: Option<&'a shared::Layout>,
    reads: shared::Reads,
    split: Option<&'a split::Layout>,
    split_reads: split::Reads,
    delta: Option<delta::DeltaDecoder>,
    bases: Bases,
    /// Whether consecutive new chunks may fetch the rest of their group in one read.
    read_ahead: bool,
    /// The highest chunk ID read so far, to detect reads in archive order.
    highest: Option<usize>,
    chunks: &'a [Chunk],
    decoder: &'a mut BlockDecoder,
}

impl<R: Read + Seek> ChunkReader<'_, R> {
    fn recover(&mut self, id: usize) -> io::Result<Outcome> {
        let chunk = &self.chunks[id];
        if let Some(layout) = self.split {
            let _read = profile::scope(Phase::ArchiveRead);
            return layout.chunk(
                self.source,
                self.end,
                &mut self.split_reads,
                id,
                chunk.stored,
            );
        }
        if let Some(layout) = self.shared {
            // Chunks are stored in first-use order, so the next new ID follows the last one read.
            let ahead = self.read_ahead && self.highest.is_some_and(|highest| id == highest + 1);
            self.highest = self.highest.max(Some(id));
            return shared::read_chunk(
                self.source,
                self.end,
                layout,
                id,
                chunk,
                &mut self.reads,
                ahead,
            );
        }
        let digest = chunk
            .payload_hash
            .as_deref()
            .map(|hash| blake3::Hash::from_hex(hash).expect("validated manifest digest"));
        let _read = profile::scope(Phase::ArchiveRead);
        recover(
            self.source,
            self.end,
            &chunk_positions(self.chunks, id, self.interleaved),
            chunk.stored,
            digest.as_ref().map(blake3::Hash::as_bytes),
            |_| true,
        )
    }

    fn decoded_chunk(&mut self, id: usize) -> io::Result<Vec<u8>> {
        if let Some(data) = self.bases.get(id) {
            return Ok(data);
        }
        if let Some(layout) = self.split {
            // A healthy read takes the bytes where they are; the content digest catches damage.
            let ahead = self.read_ahead;
            let payload = profile::time(Phase::ArchiveRead, || {
                layout.fast(
                    self.source,
                    self.end,
                    &mut self.split_reads,
                    id,
                    self.chunks[id].stored,
                    ahead,
                )
            })?;
            if let Ok(data) = self.decode_payload(id, payload) {
                return Ok(data);
            }
        }
        let (payload, _) = self.recover(id)?.required(&format!("chunk:{id}"))?;
        self.decode_payload(id, payload)
    }

    /// Decode a stored payload, through its delta base when it has one, and check its digest.
    fn decode_payload(&mut self, id: usize, payload: Vec<u8>) -> io::Result<Vec<u8>> {
        let chunks = self.chunks;
        let chunk = &chunks[id];
        let data = match chunk.base {
            Some(base) => {
                let base_data = self.decoded_chunk(base)?;
                if self.delta.is_none() {
                    self.delta = Some(delta::DeltaDecoder::new()?);
                }
                let data = profile::time(Phase::Decode, || {
                    self.delta
                        .as_mut()
                        .unwrap()
                        .decode(&base_data, &payload, chunk.size)
                })?;
                let _check = profile::scope(Phase::ContentCheck);
                if data.len() != chunk.size || blake3::hash(&data).to_hex().as_str() != chunk.hash {
                    return Err(invalid("decoded chunk does not match its manifest digest"));
                }
                data
            }
            None => decode_chunk(chunk, payload, self.decoder)?,
        };
        if self.split.is_some_and(|layout| layout.bases[id]) {
            self.bases.keep(id, &data);
        }
        Ok(data)
    }

    fn decode(&mut self, file: &ArchivedFile, mut output: impl Write) -> io::Result<()> {
        let mut digest = blake3::Hasher::new();
        for &id in &file.chunks {
            let data = self.decoded_chunk(id)?;
            if !file.hash.is_empty() {
                profile::time(Phase::ContentCheck, || digest.update(&data));
            }
            profile::time(Phase::OutputWrite, || output.write_all(&data))?;
        }
        if !file.hash.is_empty()
            && profile::time(Phase::ContentCheck, || digest.finalize())
                .to_hex()
                .as_str()
                != file.hash
        {
            return Err(invalid("decoded file does not match its manifest digest"));
        }
        Ok(())
    }
}

/// Recently decoded delta bases, within a memory budget.
#[derive(Default)]
struct Bases {
    contents: HashMap<usize, Vec<u8>>,
    order: VecDeque<usize>,
    kept: usize,
}

impl Bases {
    const BUDGET: usize = 32 << 20;

    fn get(&self, id: usize) -> Option<Vec<u8>> {
        self.contents.get(&id).cloned()
    }

    fn keep(&mut self, id: usize, data: &[u8]) {
        if self.contents.insert(id, data.to_vec()).is_none() {
            self.order.push_back(id);
            self.kept += data.len();
        }
        while self.kept > Self::BUDGET {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if let Some(content) = self.contents.remove(&old) {
                self.kept -= content.len();
            }
        }
    }
}

fn decode_chunk(
    chunk: &Chunk,
    payload: Vec<u8>,
    decoder: &mut BlockDecoder,
) -> io::Result<Vec<u8>> {
    let data = profile::time(Phase::Decode, || {
        decoder.decode(chunk.codec.coding()?, payload, chunk.size)
    })?;
    let _check = profile::scope(Phase::ContentCheck);
    if data.len() != chunk.size || blake3::hash(&data).to_hex().as_str() != chunk.hash {
        return Err(invalid("decoded chunk does not match its manifest digest"));
    }
    Ok(data)
}

fn stage_directory(destination: &Path) -> io::Result<tempfile::TempDir> {
    require_new(destination)?;
    let _create = profile::scope(Phase::OutputCreate);
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    builder.prefix(".holo-");
    builder.tempdir_in(parent(destination))
}

fn publish_directory(mut staging: tempfile::TempDir, destination: &Path) -> io::Result<()> {
    profile::time(Phase::Publish, || {
        renamore::rename_exclusive(staging.path(), destination)
    })?;
    staging.disable_cleanup(true);
    Ok(())
}

pub fn write_recovered_bytes(destination: &Path, bytes: &[u8]) -> io::Result<()> {
    require_new(destination)?;
    let mut staging = tempfile::NamedTempFile::new_in(parent(destination))?;
    staging.write_all(bytes)?;
    publish_file(staging, destination)
}

fn publish_file(staging: tempfile::NamedTempFile, destination: &Path) -> io::Result<()> {
    profile::time(Phase::Sync, || staging.as_file().sync_all())?;
    let mut path = staging.into_temp_path();
    profile::time(Phase::Publish, || {
        renamore::rename_exclusive(&path, destination)
    })?;
    path.disable_cleanup(true);
    Ok(())
}

fn require_new(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
        Ok(_) => Err(io::Error::new(
            ErrorKind::AlreadyExists,
            "output already exists",
        )),
    }
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message.into())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod quality_tests;
