use std::collections::HashMap;
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::path::Path;

use fastcdc::v2020::StreamCDC;

use super::codec::{BlockEncoder, Coding, Dictionary, RoutingStats, packed_signature};
use super::delta::{DELTA, DeltaEncoder};
use super::manifest::{
    ArchivedFile, Chunk, Entry, MAX_CHUNKS, MAX_ENTRIES, MAX_MANIFEST, MAX_REFS, Manifest,
    check_path,
};
use super::protection::{STRIPE, write_stripe};
use super::split::{self, Protection, SplitWriter};
use super::{
    CHUNK_AVG, CHUNK_MAX, CHUNK_MIN, FOOTER_SIZE, HEADER, invalid, parent, publish_file,
    require_new,
};
use crate::profile::{self, Phase, TimedRead};
use crate::{MAX_INPUT, pack, protected_len};

#[derive(Debug)]
pub struct PackStats {
    pub original_bytes: u64,
    pub unique_bytes: u64,
    pub stored_bytes: u64,
    pub archive_bytes: u64,
    pub routing: RoutingStats,
    /// Chunks stored as a delta of an earlier chunk (format 0.7).
    pub delta: usize,
}

/// Container written by `pack`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Container {
    /// Shared RaptorQ capsules, readable by every 1.x release.
    #[default]
    V05,
    /// Separate data, metadata and parity regions with a chosen protection level (HOLO 1.1).
    V07(Protection),
    /// Append-only generations, with fixed blocks for large incompressible inputs.
    V08(Protection),
}

#[derive(Default)]
pub struct PackOptions<'a> {
    pub dictionary: Option<&'a Dictionary>,
    pub structured: bool,
    pub container: Container,
}

pub fn pack_path(input: &Path, destination: &Path) -> io::Result<PackStats> {
    pack_path_with_dictionary(input, destination, None)
}

pub fn pack_path_with_dictionary(
    input: &Path,
    destination: &Path,
    dictionary: Option<&Dictionary>,
) -> io::Result<PackStats> {
    pack_path_with_options(
        input,
        destination,
        PackOptions {
            dictionary,
            ..PackOptions::default()
        },
    )
}

pub fn pack_path_with_options(
    input: &Path,
    destination: &Path,
    options: PackOptions<'_>,
) -> io::Result<PackStats> {
    pack_in_format(&[input], destination, options, 3, HEADER)
}

/// Pack several files and folders, such as a selection in a file manager, as top-level entries of one
/// folder archive. Their names must differ.
pub fn pack_items_with_options(
    inputs: &[&Path],
    destination: &Path,
    options: PackOptions<'_>,
) -> io::Result<PackStats> {
    if inputs.len() < 2 {
        return Err(invalid(
            "pack several items at once, or use pack_path_with_options",
        ));
    }
    pack_in_format(inputs, destination, options, 3, HEADER)
}

#[cfg(test)]
pub(super) fn pack_at_level(
    input: &Path,
    destination: &Path,
    dictionary: Option<&Dictionary>,
    zstd_level: i32,
) -> io::Result<PackStats> {
    pack_in_format(
        &[input],
        destination,
        PackOptions {
            dictionary,
            ..PackOptions::default()
        },
        zstd_level,
        super::CODEC_HEADER,
    )
}

#[cfg(test)]
pub(super) fn pack_v04(input: &Path, destination: &Path) -> io::Result<PackStats> {
    pack_at_level(input, destination, None, 3)
}

fn pack_in_format(
    inputs: &[&Path],
    destination: &Path,
    options: PackOptions<'_>,
    zstd_level: i32,
    header: &[u8; 6],
) -> io::Result<PackStats> {
    let output_parent = parent(destination).canonicalize()?;
    let mut sources = Vec::with_capacity(inputs.len());
    for input in inputs {
        let input: std::path::PathBuf = input.components().collect();
        let meta = checked_metadata(&input)?;
        let input = input.canonicalize()?;
        if meta.is_dir() && output_parent.starts_with(&input) {
            return Err(invalid(
                "archive output must be outside the source directory",
            ));
        }
        let name = input
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| invalid("source filename must be valid UTF-8"))?
            .to_owned();
        sources.push((name, input, meta));
    }
    let items = sources.len() > 1;
    if items {
        sources.sort_unstable_by(|left, right| left.0.cmp(&right.0));
        if sources.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err(invalid("items to pack must have different names"));
        }
    }
    let Some((_, input, meta)) = sources.first() else {
        return Err(invalid("nothing to pack"));
    };
    let (input, meta) = (input.clone(), meta.clone());
    require_new(destination)?;

    let mut staging = profile::time(Phase::OutputCreate, || {
        tempfile::NamedTempFile::new_in(output_parent)
    })?;
    let dictionary = options.dictionary;
    let mut encoder = BlockEncoder::new(dictionary, zstd_level)?;
    encoder.structured = options.structured;
    let (sink, delta, limits) = match options.container {
        Container::V07(protection) => (
            Sink::Split(Box::new(SplitWriter::new(
                staging.as_file_mut(),
                protection,
            )?)),
            Some(DeltaEncoder::new()?),
            (split::MAX_ENTRIES, split::MAX_CHUNKS, split::MAX_REFS),
        ),
        Container::V08(protection) => (
            Sink::Generation(Box::new(split::generations::Writer::standalone(
                staging.as_file_mut(),
                protection,
            )?)),
            Some(DeltaEncoder::new()?),
            (split::MAX_ENTRIES, split::MAX_CHUNKS, split::MAX_REFS),
        ),
        Container::V05 => (
            Sink::Classic(staging.as_file_mut()),
            None,
            (MAX_ENTRIES, MAX_CHUNKS, MAX_REFS),
        ),
    };
    let classic = matches!(sink, Sink::Classic(_));
    let mut writer = Writer {
        sink,
        delta,
        limits,
        encoder,
        dictionary,
        manifest: Manifest {
            folder: items || meta.is_dir(),
            chunks: Vec::new(),
            entries: Vec::new(),
            dictionary: None,
            protection_groups: (classic && header == HEADER).then(Vec::new),
            index: None,
        },
        ids: HashMap::new(),
        stripe: Vec::new(),
        group: Vec::new(),
        logical_offset: header.len() as u64,
        discovered: 0,
        refs: 0,
        stats: PackStats {
            original_bytes: 0,
            unique_bytes: 0,
            stored_bytes: 0,
            archive_bytes: 0,
            routing: RoutingStats::default(),
            delta: 0,
        },
    };
    if classic {
        writer.file().write_all(header)?;
        writer.stats.archive_bytes = HEADER.len() as u64;
    }

    if items {
        writer.discovered = sources.len();
        if writer.discovered > writer.limits.0 {
            return Err(invalid("too many archive entries"));
        }
        for (name, path, meta) in &sources {
            check_path(name)?;
            if meta.is_dir() {
                writer.manifest.entries.push(Entry {
                    path: name.clone(),
                    file: None,
                });
                writer.walk(path, name, meta)?;
            } else {
                let file = writer.read_file(path, name)?;
                writer.manifest.entries.push(Entry {
                    path: name.clone(),
                    file: Some(file),
                });
            }
        }
    } else if meta.is_dir() {
        writer.walk(&input, "", &meta)?;
    } else {
        let name = input
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| invalid("source filename must be valid UTF-8"))?;
        check_path(name)?;
        let file = writer.read_file(&input, name)?;
        writer.manifest.entries.push(Entry {
            path: name.to_owned(),
            file: Some(file),
        });
    }
    let stats = writer.finish(header)?;
    publish_file(staging, destination)?;
    Ok(stats)
}

enum Sink<'a> {
    Classic(&'a mut File),
    Split(Box<SplitWriter<'a>>),
    Generation(Box<split::generations::Writer<'a>>),
}

struct Writer<'a> {
    sink: Sink<'a>,
    delta: Option<DeltaEncoder>,
    /// Entries, unique chunks and chunk references the container accepts.
    limits: (usize, usize, usize),
    encoder: BlockEncoder<'a>,
    dictionary: Option<&'a Dictionary>,
    manifest: Manifest,
    ids: HashMap<blake3::Hash, usize>,
    stripe: Vec<Vec<u8>>,
    group: Vec<u8>,
    logical_offset: u64,
    discovered: usize,
    refs: usize,
    stats: PackStats,
}

impl Writer<'_> {
    fn file(&mut self) -> &mut File {
        match &mut self.sink {
            Sink::Classic(file) => file,
            Sink::Split(_) | Sink::Generation(_) => {
                unreachable!("the split writers have no classic frames")
            }
        }
    }

    fn walk(&mut self, dir: &Path, prefix: &str, before: &Metadata) -> io::Result<()> {
        let mut discovered = self.discovered;
        let result = walk_source(
            dir,
            prefix,
            before,
            &mut discovered,
            self.limits.0,
            &mut |path, relative, directory| {
                let file = if directory {
                    None
                } else {
                    Some(self.read_file(path, &relative)?)
                };
                self.manifest.entries.push(Entry {
                    path: relative,
                    file,
                });
                Ok(())
            },
        );
        self.discovered = discovered;
        result
    }

    fn read_file(&mut self, path: &Path, relative: &str) -> io::Result<ArchivedFile> {
        let (file, before) = profile::time(Phase::Scan, || open_source(path))?;
        let before = &before;
        let mut hash = blake3::Hasher::new();
        let mut size = 0;
        let mut chunks = Vec::new();
        let mut packed = false;
        let source = TimedRead(
            (&file).take(before.len().saturating_add(1)),
            Phase::SourceRead,
        );
        let mut boundaries: Box<dyn Iterator<Item = io::Result<Vec<u8>>>> =
            if matches!(self.sink, Sink::Generation(_)) {
                let mut source = source;
                Box::new(std::iter::from_fn(move || {
                    let mut bytes = Vec::with_capacity(CHUNK_MAX);
                    match source
                        .by_ref()
                        .take(CHUNK_MAX as u64)
                        .read_to_end(&mut bytes)
                    {
                        Ok(0) => None,
                        Ok(_) => Some(Ok(bytes)),
                        Err(error) => Some(Err(error)),
                    }
                }))
            } else {
                Box::new(
                    StreamCDC::new(source, CHUNK_MIN, CHUNK_AVG, CHUNK_MAX)
                        .map(|item| item.map(|chunk| chunk.data).map_err(io::Error::other)),
                )
            };
        loop {
            let chunking = profile::scope_excluding(Phase::Chunking, Phase::SourceRead);
            let Some(item) = boundaries.next() else {
                break;
            };
            drop(chunking);
            let data = item?;
            self.refs += 1;
            size += data.len() as u64;
            if self.refs > self.limits.2 || size > before.len() {
                return Err(invalid("too many chunk references or source file grew"));
            }
            if size == data.len() as u64 {
                packed = packed_signature(&data);
            }
            profile::time(Phase::ChunkHash, || hash.update(&data));
            chunks.push(self.store_chunk(relative, &data, packed)?);
        }
        let _scan = profile::scope(Phase::Scan);
        unchanged(before, &file.metadata()?)?;
        unchanged(before, &checked_metadata(path)?)?;
        if size != before.len() {
            return Err(invalid("source file size changed during pack"));
        }
        self.stats.original_bytes += size;
        Ok(ArchivedFile {
            size,
            hash: hash.finalize().to_hex().to_string(),
            chunks,
        })
    }

    fn store_chunk(&mut self, path: &str, data: &[u8], packed: bool) -> io::Result<usize> {
        let hashing = profile::scope(Phase::ChunkHash);
        let hash = blake3::hash(data);
        if let Some(&id) = self.ids.get(&hash) {
            return Ok(id);
        }
        drop(hashing);
        let id = self.manifest.chunks.len();
        if id == self.limits.1 {
            return Err(invalid("too many unique chunks"));
        }
        let (codec, payload) =
            profile::time(Phase::Encode, || self.encoder.encode(path, data, packed))?;
        if codec == Coding::ZstdDictionary && self.manifest.dictionary.is_none() {
            self.manifest.dictionary = self
                .dictionary
                .map(|dict| dict.digest().to_hex().to_string());
        }
        if !matches!(self.sink, Sink::Classic(_)) {
            let routed = payload.len();
            let delta = match &mut self.delta {
                Some(delta) => profile::time(Phase::Encode, || {
                    delta.encode(id, data, codec != Coding::Raw, routed)
                })?,
                None => None,
            };
            let (tag, base, payload) = match delta {
                Some((base, encoded)) => (super::codec::Codec::Id(DELTA), Some(base), encoded),
                None => (codec.tag(), None, payload.into_owned()),
            };
            profile::time(Phase::ArchiveWrite, || match &mut self.sink {
                Sink::Split(sink) => sink.add(&payload),
                Sink::Generation(sink) => sink.add_payload(&payload),
                Sink::Classic(_) => unreachable!(),
            })?;
            self.stats.delta += usize::from(base.is_some());
            self.manifest.chunks.push(Chunk {
                offset: 0,
                stored: payload.len(),
                size: data.len(),
                codec: tag,
                hash: hash.to_hex().to_string(),
                payload_hash: None,
                base,
            });
            self.ids.insert(hash, id);
            self.stats.unique_bytes += data.len() as u64;
            self.stats.stored_bytes += payload.len() as u64;
            return Ok(id);
        }
        let payload = payload.as_ref();
        let offset = self.logical_offset;
        self.logical_offset += protected_len(payload.len()) as u64;
        if self.manifest.protection_groups.is_some() {
            if self.group.len() + payload.len() > MAX_INPUT {
                self.flush_group()?;
            }
            self.group.extend_from_slice(payload);
        } else {
            let frame = pack(payload)?;
            self.stats.archive_bytes += frame.len() as u64;
            self.stripe.push(frame);
            if self.stripe.len() == STRIPE {
                self.flush_stripe()?;
            }
        }
        self.manifest.chunks.push(Chunk {
            offset,
            stored: payload.len(),
            size: data.len(),
            codec: codec.tag(),
            hash: hash.to_hex().to_string(),
            payload_hash: Some(profile::time(Phase::ChunkHash, || {
                blake3::hash(payload).to_hex().to_string()
            })),
            base: None,
        });
        self.ids.insert(hash, id);
        self.stats.unique_bytes += data.len() as u64;
        self.stats.stored_bytes += payload.len() as u64;
        Ok(id)
    }

    fn flush_stripe(&mut self) -> io::Result<()> {
        let stripe = std::mem::take(&mut self.stripe);
        profile::time(Phase::ArchiveWrite, || write_stripe(self.file(), &stripe))?;
        self.stripe.clear();
        Ok(())
    }

    fn flush_group(&mut self) -> io::Result<()> {
        if !self.group.is_empty() {
            let groups = self
                .manifest
                .protection_groups
                .as_mut()
                .expect("shared writer");
            let digest = profile::time(Phase::Protect, || blake3::hash(&self.group));
            groups.push(digest.to_hex().to_string());
            let frame = pack(&self.group)?;
            profile::time(Phase::ArchiveWrite, || self.file().write_all(&frame))?;
            self.stats.archive_bytes += frame.len() as u64;
            self.group.clear();
        }
        Ok(())
    }

    fn append_frame(&mut self, data: &[u8]) -> io::Result<u64> {
        let offset = self.stats.archive_bytes;
        let frame = pack(data)?;
        profile::time(Phase::ArchiveWrite, || self.file().write_all(&frame))?;
        self.stats.archive_bytes += frame.len() as u64;
        Ok(offset)
    }

    fn finish(mut self, header: &[u8; 6]) -> io::Result<PackStats> {
        self.stats.routing = std::mem::take(&mut self.encoder.stats);
        if let Sink::Generation(sink) = self.sink {
            self.stats.archive_bytes =
                profile::time(Phase::Manifest, || sink.finish_pack(self.manifest))?;
            return Ok(self.stats);
        }
        if let Sink::Split(sink) = self.sink {
            self.stats.archive_bytes =
                profile::time(Phase::Manifest, || sink.finish(&self.manifest, None))?;
            return Ok(self.stats);
        }
        self.flush_stripe()?;
        self.flush_group()?;
        let manifest_offset = self.stats.archive_bytes;
        let manifest = profile::time(Phase::Manifest, || {
            self.manifest.validate(manifest_offset, header[5])?;
            serde_json::to_vec(&self.manifest).map_err(io::Error::other)
        })?;
        if manifest.len() > MAX_MANIFEST {
            return Err(invalid("archive manifest exceeds 16 MiB"));
        }
        for segment in manifest.chunks(MAX_INPUT) {
            self.append_frame(segment)?;
        }
        let mut footer = [0; FOOTER_SIZE];
        footer[..6].copy_from_slice(header);
        footer[6..14].copy_from_slice(&manifest_offset.to_le_bytes());
        footer[14..18].copy_from_slice(&(manifest.len() as u32).to_le_bytes());
        footer[18..].copy_from_slice(blake3::hash(&manifest).as_bytes());
        self.append_frame(&footer)?;
        Ok(self.stats)
    }
}

/// Open a source file without following links, with the metadata it had when opened.
pub(super) fn walk_source(
    dir: &Path,
    prefix: &str,
    before: &Metadata,
    discovered: &mut usize,
    limit: usize,
    visit: &mut impl FnMut(&Path, String, bool) -> io::Result<()>,
) -> io::Result<()> {
    let scan = profile::scope(Phase::Scan);
    let mut children = Vec::new();
    for child in fs::read_dir(dir)? {
        *discovered += 1;
        if *discovered > limit {
            return Err(invalid("too many archive entries"));
        }
        let child = child?;
        let regular = child.file_type()?.is_file();
        let name = child
            .file_name()
            .into_string()
            .map_err(|_| invalid("source filename must be valid UTF-8"))?;
        children.push((name, regular));
    }
    children.sort_unstable();
    drop(scan);
    for (name, regular) in children {
        let path = dir.join(&name);
        let relative = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        check_path(&relative)?;
        if !regular {
            let meta = profile::time(Phase::Scan, || checked_metadata(&path))?;
            if meta.is_dir() {
                visit(&path, relative.clone(), true)?;
                walk_source(&path, &relative, &meta, discovered, limit, visit)?;
                continue;
            }
        }
        visit(&path, relative, false)?;
    }
    let _scan = profile::scope(Phase::Scan);
    unchanged(before, &checked_metadata(dir)?)
}

pub(super) fn open_source(path: &Path) -> io::Result<(File, Metadata)> {
    #[cfg(windows)]
    {
        // Opening the entry itself replaces a separate query by path, which costs a full open
        // on Windows. A link or other reparse point then shows up in the handle's attributes.
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let metadata = supported(path, file.metadata()?)?;
        if !metadata.is_file() {
            return Err(invalid("source changed during pack"));
        }
        Ok((file, metadata))
    }
    #[cfg(not(windows))]
    {
        // Checking first keeps links unfollowed and avoids blocking on a FIFO.
        let before = checked_metadata(path)?;
        let file = File::open(path)?;
        unchanged(&before, &file.metadata()?)?;
        Ok((file, before))
    }
}

pub(super) fn checked_metadata(path: &Path) -> io::Result<Metadata> {
    supported(path, fs::symlink_metadata(path)?)
}

/// Accept regular files and directories, rejecting links and Windows reparse points.
fn supported(path: &Path, metadata: Metadata) -> io::Result<Metadata> {
    let link = metadata.file_type().is_symlink();
    #[cfg(windows)]
    let link = {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        link || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    };
    if link || !(metadata.is_file() || metadata.is_dir()) {
        return Err(invalid(format!(
            "unsupported source entry: {}",
            path.display()
        )));
    }
    Ok(metadata)
}

pub(super) fn unchanged(before: &Metadata, after: &Metadata) -> io::Result<()> {
    if before.is_file() != after.is_file()
        || before.is_dir() != after.is_dir()
        || before.len() != after.len()
        || before.modified()? != after.modified()?
    {
        return Err(invalid("source changed during pack"));
    }
    Ok(())
}
