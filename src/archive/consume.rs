//! Extract an archive while it shrinks, for disks without room for the archive and its files.
//!
//! A consuming extraction writes the files and cuts the archive from its end as the chunks stored
//! there reach the disk, so the volume needs room for the extracted files and a small margin,
//! not for both copies at once. Formats 0.7 and 0.8 qualify: every chunk sits at a known offset.
//!
//! The run is built to never lose data:
//!
//! - The whole archive is verified first. Damage that protection would repair refuses the run,
//!   because the first cut removes the parity and the metadata at the end of the file.
//! - Before the first cut, a journal next to the archive records where every chunk is, how to
//!   decode it and the start of its BLAKE3 digest. A run stopped at any point, by an error, a
//!   crash or a power loss, resumes with the same command.
//! - Chunks are processed from the end of the archive. The archive is cut only after the files
//!   written from the part being cut are flushed, and every write is idempotent, so a resumed run
//!   simply rewrites what may not have reached the disk.
//! - Files go to a hidden folder next to the destination, published by one rename at the end.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::codec::{BlockDecoder, Codec};
use super::manifest::check_path;
use super::split::Layout;
use super::{Archive, Bases, GroupState, delta, invalid, require_new};
use crate::progress;

mod space;

pub use space::{free_bytes, same_volume, supports_holes};

const JOURNAL_MAGIC: &[u8; 8] = b"HOLOJRN1";
const JOURNAL_VERSION: u32 = 1;
/// Free space left on the volume beyond the peak the extraction needs.
pub const RESERVE: u64 = 256 << 20;
/// The archive is cut after this many bytes can go, or after this many files were written.
const BATCH_BYTES: u64 = if cfg!(test) { 256 << 10 } else { 64 << 20 };
const BATCH_FILES: usize = 256;
const NO_BASE: u32 = u32::MAX;
/// File system metadata and the journal, which the estimate of the peak does not model.
const OVERHEAD: u64 = 32 << 20;
const CHUNK_RECORD: usize = 8 + 4 + 4 + 2 + 4 + 8;

/// What extracting an archive needs from the destination volume, in bytes.
#[derive(Clone, Copy, Debug)]
pub struct Space {
    /// The size of the extracted files.
    pub output: u64,
    /// The size of the archive.
    pub archive: u64,
    /// Free space a normal extraction needs: the archive stays.
    pub keep: u64,
    /// Free space an extraction that consumes the archive needs at its peak.
    pub consume: u64,
    /// Free space now, when the system reports it.
    pub free: Option<u64>,
    /// Whether files on the destination volume can have holes.
    pub holes: bool,
    /// Whether the archive is on the destination volume, so its space comes back there.
    pub same_volume: bool,
}

pub struct ConsumeOptions<'a> {
    pub dictionaries: Option<&'a Path>,
    /// Snapshots older than the current version are lost with the archive.
    pub discard_snapshots: bool,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    path: String,
    size: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct Header {
    version: u32,
    /// The first bytes of the archive, which the cuts never reach, to recognise it on resume.
    archive_header: String,
    original_len: u64,
    destination: PathBuf,
    staging: PathBuf,
    dictionary: Option<String>,
    holes: bool,
    chunks: u64,
    entries: Vec<Entry>,
}

#[derive(Clone, Copy)]
struct Chunk {
    start: u64,
    stored: u32,
    size: u32,
    coding: u16,
    base: u32,
    /// The first eight bytes of the BLAKE3 digest of the decoded chunk.
    check: [u8; 8],
}

impl Chunk {
    fn end(self) -> u64 {
        self.start + u64::from(self.stored)
    }
}

struct Plan {
    header: Header,
    chunks: Vec<Chunk>,
    /// The chunk IDs of each entry; empty for folders and empty files.
    files: Vec<Vec<u32>>,
    /// The end of the last byte a chunk needs in the archive, through its delta bases.
    reach: Vec<u64>,
    /// Every chunk that some file uses, last in the archive first.
    order: Vec<u32>,
    /// Where each used chunk goes: entry and offset in the file.
    uses: HashMap<u32, Vec<(u32, u64)>>,
}

/// The journal of an extraction in progress, next to the archive.
pub fn journal_path(archive: &Path) -> PathBuf {
    let mut name = archive.as_os_str().to_owned();
    name.push(".unpacking");
    PathBuf::from(name)
}

fn header_len() -> u64 {
    Layout::header_len()
}

impl Plan {
    fn build(
        archive: &Archive<File>,
        destination: &Path,
        staging: &Path,
        holes: bool,
        header: Vec<u8>,
        original_len: u64,
    ) -> io::Result<Self> {
        let layout = archive.split.as_ref().ok_or_else(unsupported)?;
        let manifest = &archive.manifest;
        let mut chunks = Vec::with_capacity(manifest.chunks.len());
        for (id, chunk) in manifest.chunks.iter().enumerate() {
            let digest =
                blake3::Hash::from_hex(&chunk.hash).map_err(|_| invalid("invalid chunk digest"))?;
            let Codec::Id(coding) = chunk.codec.coding()?.tag() else {
                return Err(invalid("unexpected codec tag"));
            };
            chunks.push(Chunk {
                start: layout.chunk_start(id),
                stored: u32::try_from(chunk.stored).map_err(|_| invalid("chunk too large"))?,
                size: u32::try_from(chunk.size).map_err(|_| invalid("chunk too large"))?,
                coding,
                base: match chunk.base {
                    Some(base) => u32::try_from(base).map_err(|_| invalid("too many chunks"))?,
                    None => NO_BASE,
                },
                check: digest.as_bytes()[..8].try_into().unwrap(),
            });
        }
        let mut entries = Vec::with_capacity(manifest.entries.len());
        let mut files = Vec::with_capacity(manifest.entries.len());
        for entry in &manifest.entries {
            entries.push(Entry {
                path: entry.path.clone(),
                size: entry.file.as_ref().map(|file| file.size),
            });
            files.push(match &entry.file {
                Some(file) => file
                    .chunks
                    .iter()
                    .map(|&id| u32::try_from(id).map_err(|_| invalid("too many chunks")))
                    .collect::<io::Result<_>>()?,
                None => Vec::new(),
            });
        }
        let header = Header {
            version: JOURNAL_VERSION,
            archive_header: hex(&header),
            original_len,
            destination: destination.to_path_buf(),
            staging: staging.to_path_buf(),
            dictionary: manifest.dictionary.clone(),
            holes,
            chunks: chunks.len() as u64,
            entries,
        };
        Self::complete(header, chunks, files)
    }

    /// Derive the processing order from the stored parts, checking them as a reader would.
    fn complete(header: Header, chunks: Vec<Chunk>, files: Vec<Vec<u32>>) -> io::Result<Self> {
        if header.entries.len() != files.len() || header.chunks != chunks.len() as u64 {
            return Err(invalid("journal tables do not match"));
        }
        for chunk in &chunks {
            if chunk.start < header_len()
                || chunk.end() > header.original_len
                || (chunk.base != NO_BASE && chunk.base as usize >= chunks.len())
            {
                return Err(invalid("journal chunk out of range"));
            }
        }
        // Reach through delta bases, which must stay readable until their dependents are done.
        let mut reach = vec![0u64; chunks.len()];
        for id in 0..chunks.len() {
            let mut path = Vec::new();
            let mut current = id;
            while reach[current] == 0 {
                path.push(current);
                if path.len() > chunks.len() {
                    return Err(invalid("delta bases form a cycle"));
                }
                match chunks[current].base {
                    NO_BASE => break,
                    base => current = base as usize,
                }
            }
            let mut value = if reach[current] == 0 {
                0
            } else {
                reach[current]
            };
            for &node in path.iter().rev() {
                value = value.max(chunks[node].end());
                reach[node] = value;
            }
        }
        let mut uses: HashMap<u32, Vec<(u32, u64)>> = HashMap::new();
        for (index, (entry, ids)) in header.entries.iter().zip(&files).enumerate() {
            check_path(&entry.path)?;
            let mut offset = 0u64;
            for &id in ids {
                let chunk = chunks
                    .get(id as usize)
                    .ok_or_else(|| invalid("journal file names a missing chunk"))?;
                uses.entry(id).or_default().push((index as u32, offset));
                offset += u64::from(chunk.size);
            }
            if entry.size.is_some_and(|size| size != offset)
                || (entry.size.is_none() && !ids.is_empty())
            {
                return Err(invalid("journal file size does not match its chunks"));
            }
        }
        let mut order: Vec<u32> = uses.keys().copied().collect();
        order.sort_unstable_by(|&a, &b| {
            (reach[b as usize], chunks[b as usize].start)
                .cmp(&(reach[a as usize], chunks[a as usize].start))
        });
        Ok(Self {
            header,
            chunks,
            files,
            reach,
            order,
            uses,
        })
    }

    fn encode(&self) -> io::Result<Vec<u8>> {
        let header = serde_json::to_vec(&self.header).map_err(io::Error::other)?;
        let mut raw = Vec::with_capacity(16 + header.len() + self.chunks.len() * CHUNK_RECORD);
        raw.extend_from_slice(JOURNAL_MAGIC);
        raw.extend_from_slice(&(header.len() as u64).to_le_bytes());
        raw.extend_from_slice(&header);
        for chunk in &self.chunks {
            raw.extend_from_slice(&chunk.start.to_le_bytes());
            raw.extend_from_slice(&chunk.stored.to_le_bytes());
            raw.extend_from_slice(&chunk.size.to_le_bytes());
            raw.extend_from_slice(&chunk.coding.to_le_bytes());
            raw.extend_from_slice(&chunk.base.to_le_bytes());
            raw.extend_from_slice(&chunk.check);
        }
        for ids in &self.files {
            raw.extend_from_slice(&(ids.len() as u64).to_le_bytes());
            for id in ids {
                raw.extend_from_slice(&id.to_le_bytes());
            }
        }
        let mut stored = zstd::bulk::compress(&raw, 3)?;
        let digest = blake3::hash(&stored);
        stored.extend_from_slice(digest.as_bytes());
        Ok(stored)
    }

    fn decode(bytes: &[u8]) -> io::Result<Self> {
        let damaged = || invalid("the extraction journal is damaged");
        let (stored, digest) = bytes.split_at(bytes.len().checked_sub(32).ok_or_else(damaged)?);
        if blake3::hash(stored).as_bytes() != digest {
            return Err(damaged());
        }
        let raw = zstd::stream::decode_all(stored)?;
        let mut reader = Cursor { bytes: &raw, at: 0 };
        if reader.take(8)? != JOURNAL_MAGIC {
            return Err(damaged());
        }
        let length = reader.u64()? as usize;
        let header: Header = serde_json::from_slice(reader.take(length)?).map_err(|_| damaged())?;
        if header.version != JOURNAL_VERSION {
            return Err(invalid(
                "the extraction journal comes from another HOLO version",
            ));
        }
        let count = usize::try_from(header.chunks).map_err(|_| damaged())?;
        if count > raw.len() / CHUNK_RECORD {
            return Err(damaged());
        }
        let mut chunks = Vec::with_capacity(count);
        for _ in 0..count {
            chunks.push(Chunk {
                start: reader.u64()?,
                stored: reader.u32()?,
                size: reader.u32()?,
                coding: u16::from_le_bytes(reader.take(2)?.try_into().unwrap()),
                base: reader.u32()?,
                check: reader.take(8)?.try_into().unwrap(),
            });
        }
        let mut files = Vec::with_capacity(header.entries.len());
        for _ in 0..header.entries.len() {
            let length = usize::try_from(reader.u64()?).map_err(|_| damaged())?;
            if length > raw.len() / 4 {
                return Err(damaged());
            }
            let mut ids = Vec::with_capacity(length);
            for _ in 0..length {
                ids.push(reader.u32()?);
            }
            files.push(ids);
        }
        if reader.at != raw.len() {
            return Err(damaged());
        }
        Self::complete(header, chunks, files)
    }

    fn output_bytes(&self) -> u64 {
        self.header
            .entries
            .iter()
            .filter_map(|entry| entry.size)
            .sum()
    }

    fn file_count(&self) -> u64 {
        self.header
            .entries
            .iter()
            .filter(|entry| entry.size.is_some())
            .count() as u64
    }

    /// Where the archive may be cut once the chunks before `position` in the order are done.
    fn cut_after(&self, position: usize) -> u64 {
        self.order
            .get(position + 1)
            .map_or(header_len(), |&next| self.reach[next as usize])
    }

    /// The most space the run adds to the volume at once, starting from an archive of `length`
    /// bytes. It follows the same batches as the run. Files written before a resume already take
    /// their space and do not count again.
    fn peak(&self, length: u64, frees: bool) -> u64 {
        let first = self.first_pending(length);
        let mut written = vec![0u64; self.files.len()];
        let mut dirty = std::collections::HashSet::new();
        let (mut output, mut archive, mut peak) = (0u64, length, 0u64);
        for (position, &id) in self.order.iter().enumerate() {
            let size = u64::from(self.chunks[id as usize].size);
            for &(entry, offset) in &self.uses[&id] {
                let slot = &mut written[entry as usize];
                // Without holes, writing far into a file allocates everything before it.
                let grown = if self.header.holes {
                    size
                } else {
                    (offset + size).saturating_sub(*slot)
                };
                *slot = (*slot).max(offset + size);
                if position >= first {
                    output += grown;
                    dirty.insert(entry);
                }
            }
            if position < first {
                continue;
            }
            peak = peak.max((output + archive).saturating_sub(length));
            let cut = self.cut_after(position).max(header_len());
            let last = position + 1 == self.order.len();
            if frees
                && (last
                    || archive.saturating_sub(cut) >= BATCH_BYTES
                    || dirty.len() >= BATCH_FILES)
            {
                dirty.clear();
                archive = archive.min(cut);
            }
        }
        peak
    }
    /// The first chunk in the order that the archive still holds at `length`.
    fn first_pending(&self, length: u64) -> usize {
        self.order
            .iter()
            .position(|&id| self.reach[id as usize] <= length)
            .unwrap_or(self.order.len())
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Cursor<'_> {
    fn take(&mut self, length: usize) -> io::Result<&[u8]> {
        let end = self
            .at
            .checked_add(length)
            .filter(|&end| end <= self.bytes.len())
            .ok_or_else(|| invalid("the extraction journal is damaged"))?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }

    fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unsupported() -> io::Error {
    io::Error::new(
        ErrorKind::Unsupported,
        "extracting while freeing space needs a format 0.7 or 0.8 archive; extract this one normally",
    )
}

fn read_header(file: &mut File) -> io::Result<Vec<u8>> {
    let mut header = vec![0; header_len() as usize];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut header)?;
    Ok(header)
}

/// The folder that will hold the destination, which must exist.
fn destination_parent(destination: &Path) -> io::Result<PathBuf> {
    let parent = match destination.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    if !parent.is_dir() {
        return Err(io::Error::new(
            ErrorKind::NotFound,
            "the destination folder does not exist",
        ));
    }
    Ok(parent)
}

fn open_checked(archive_path: &Path, dictionaries: Option<&Path>) -> io::Result<Archive<File>> {
    let archive = Archive::open_with_dictionary_dir(File::open(archive_path)?, dictionaries)?;
    if archive.split.is_none() {
        return Err(unsupported());
    }
    Ok(archive)
}

/// The destination of an interrupted extraction of `archive_path`, when its journal is there.
pub fn pending_destination(archive_path: &Path) -> io::Result<Option<PathBuf>> {
    let journal = journal_path(archive_path);
    if !journal.exists() {
        return Ok(None);
    }
    Ok(Some(Plan::decode(&fs::read(&journal)?)?.header.destination))
}

/// What extracting `archive_path` into the new folder `destination` needs, without changing anything.
pub fn space(
    archive_path: &Path,
    destination: &Path,
    dictionaries: Option<&Path>,
) -> io::Result<Space> {
    let parent = destination_parent(destination)?;
    let mut file = File::open(archive_path)?;
    let length = file.metadata()?.len();
    let header = read_header(&mut file)?;
    let archive = open_checked(archive_path, dictionaries)?;
    let holes = supports_holes(&parent)?;
    let same = same_volume(archive_path, &parent)?;
    let plan = Plan::build(&archive, destination, &parent, holes, header, length)?;
    let output = plan.output_bytes();
    Ok(Space {
        output,
        archive: length,
        keep: output,
        consume: plan.peak(length, same) + OVERHEAD,
        free: free_bytes(&parent),
        holes,
        same_volume: same,
    })
}

/// Extract `archive_path` into the new folder `destination`, deleting the archive as its content
/// reaches the disk. When a journal shows an earlier run, this continues it.
pub fn unpack_consuming(
    archive_path: &Path,
    destination: &Path,
    options: &ConsumeOptions<'_>,
) -> io::Result<()> {
    let journal = journal_path(archive_path);
    if journal.exists() {
        let plan = Plan::decode(&fs::read(&journal)?)?;
        if !same_path(&plan.header.destination, destination) {
            return Err(io::Error::new(
                ErrorKind::AlreadyExists,
                format!(
                    "an interrupted extraction of this archive goes to {}; run it again with that destination",
                    plan.header.destination.display()
                ),
            ));
        }
        return run(archive_path, &journal, &plan, options.dictionaries);
    }

    require_new(destination)?;
    let parent = destination_parent(destination)?;
    let mut file = File::open(archive_path)?;
    let length = file.metadata()?.len();
    let header = read_header(&mut file)?;
    drop(file);
    let mut archive = open_checked(archive_path, options.dictionaries)?;
    let snapshots = archive.snapshots().len();
    if snapshots > 0 && !options.discard_snapshots {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!(
                "the archive keeps {snapshots} snapshots, which an extraction that frees space deletes; \
                 extract normally, or confirm with --discard-snapshots"
            ),
        ));
    }
    archive.check_dictionary()?;
    // The first cut removes the parity, so the whole archive must be intact now.
    if archive.verify()?.state() != GroupState::Intact {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "the archive is damaged; extract it normally, which repairs it, or write a repaired copy with heal first",
        ));
    }
    let holes = supports_holes(&parent)?;
    let same = same_volume(archive_path, &parent)?;
    let name = destination
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("holo");
    let staging = tempfile::Builder::new()
        .prefix(&format!(".{name}.holo-partial-"))
        .tempdir_in(&parent)?
        .keep();
    let result = (|| {
        let plan = Plan::build(&archive, destination, &staging, holes, header, length)?;
        drop(archive);
        if let Some(free) = free_bytes(&parent) {
            let needed = plan.peak(length, same) + OVERHEAD + RESERVE;
            if free < needed {
                return Err(io::Error::new(
                    ErrorKind::StorageFull,
                    format!(
                        "not enough free space: extracting while freeing space needs {needed} bytes free, the volume has {free}"
                    ),
                ));
            }
        }
        write_journal(&journal, &plan)?;
        Ok(plan)
    })();
    let plan = match result {
        Ok(plan) => plan,
        Err(error) => {
            let _ = fs::remove_dir_all(&staging);
            return Err(error);
        }
    };
    run(archive_path, &journal, &plan, options.dictionaries)
}

fn same_path(first: &Path, second: &Path) -> bool {
    let absolute = |path: &Path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let (first, second) = (absolute(first), absolute(second));
    if cfg!(windows) {
        first
            .to_string_lossy()
            .eq_ignore_ascii_case(&second.to_string_lossy())
    } else {
        first == second
    }
}

fn write_journal(journal: &Path, plan: &Plan) -> io::Result<()> {
    let bytes = plan.encode()?;
    let parent = journal
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = tempfile::Builder::new()
        .prefix(".holo-journal-")
        .tempfile_in(parent)?;
    temporary.write_all(&bytes)?;
    temporary.as_file().sync_all()?;
    temporary
        .persist_noclobber(journal)
        .map_err(|error| error.error)?;
    sync_folder(parent);
    Ok(())
}

/// Flush a folder's entries where the system allows it, so a rename or a new file survives a crash.
fn sync_folder(path: &Path) {
    #[cfg(unix)]
    if let Ok(folder) = File::open(path) {
        let _ = folder.sync_all();
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Work through the plan from wherever the archive's length shows it stopped.
fn run(
    archive_path: &Path,
    journal: &Path,
    plan: &Plan,
    dictionaries: Option<&Path>,
) -> io::Result<()> {
    let header = &plan.header;
    if !archive_path.exists() {
        // The files were published before the archive was deleted; only the journal is left.
        if header.destination.exists() && !header.staging.exists() {
            fs::remove_file(journal)?;
            return Ok(());
        }
        return Err(io::Error::new(
            ErrorKind::NotFound,
            "the archive of this interrupted extraction is gone; the extracted part is in the staging folder",
        ));
    }
    let mut archive = OpenOptions::new()
        .read(true)
        .write(true)
        .open(archive_path)?;
    if hex(&read_header(&mut archive)?) != header.archive_header {
        return Err(invalid("the archive does not match its extraction journal"));
    }
    if !header.staging.exists() {
        if header.destination.exists() {
            // Published before the archive was deleted.
            drop(archive);
            fs::remove_file(archive_path)?;
            fs::remove_file(journal)?;
            return Ok(());
        }
        return Err(io::Error::new(
            ErrorKind::NotFound,
            "the staging folder of this interrupted extraction is gone",
        ));
    }
    let mut length = archive.metadata()?.len();
    if length > header.original_len {
        return Err(invalid("the archive grew after its extraction started"));
    }
    let first = plan.first_pending(length);
    let staging = &header.staging;
    if let Some(free) = free_bytes(staging) {
        let frees = same_volume(archive_path, staging)?;
        let needed = plan.peak(length, frees) + OVERHEAD + RESERVE;
        if free < needed {
            return Err(io::Error::new(
                ErrorKind::StorageFull,
                format!(
                    "not enough free space to continue: the rest of the extraction needs {needed} bytes free, the volume has {free}"
                ),
            ));
        }
    }

    // Folders and empty files first; files with content are created by their first write.
    for (entry, ids) in header.entries.iter().zip(&plan.files) {
        let path = staging.join(&entry.path);
        match entry.size {
            None => fs::create_dir_all(&path)?,
            Some(_) if ids.is_empty() => {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .open(&path)?;
            }
            Some(_) => {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
            }
        }
    }

    progress::plan(plan.output_bytes(), plan.file_count());
    let mut remaining = vec![0usize; plan.files.len()];
    for &id in &plan.order[first..] {
        for &(entry, _) in &plan.uses[&id] {
            remaining[entry as usize] += 1;
        }
    }
    for (index, entry) in header.entries.iter().enumerate() {
        if entry.size.is_some() && remaining[index] == 0 {
            progress::file_done();
        }
    }
    let done: u64 = plan.order[..first]
        .iter()
        .map(|&id| u64::from(plan.chunks[id as usize].size) * plan.uses[&id].len() as u64)
        .sum();
    progress::advance(done);

    let mut decoder = Decoder {
        plan,
        archive: &mut archive,
        blocks: BlockDecoder::new(header.dictionary.as_deref(), dictionaries)?,
        delta: None,
        bases: Bases::default(),
        is_base: {
            let mut is_base = vec![false; plan.chunks.len()];
            for chunk in &plan.chunks {
                if chunk.base != NO_BASE {
                    is_base[chunk.base as usize] = true;
                }
            }
            is_base
        },
    };
    let mut dirty: HashMap<u32, File> = HashMap::new();
    for position in first..plan.order.len() {
        #[cfg(test)]
        if position - first >= STOP_AFTER.with(std::cell::Cell::get) {
            return Err(ErrorKind::Interrupted.into());
        }
        let id = plan.order[position];
        let data = decoder.decoded(id as usize)?;
        for &(entry, offset) in &plan.uses[&id] {
            let file = match dirty.entry(entry) {
                std::collections::hash_map::Entry::Occupied(slot) => slot.into_mut(),
                std::collections::hash_map::Entry::Vacant(slot) => slot.insert(open_output(
                    &staging.join(&header.entries[entry as usize].path),
                    header.holes,
                )?),
            };
            write_at(file, offset, &data)?;
            progress::advance(data.len() as u64);
            remaining[entry as usize] -= 1;
            if remaining[entry as usize] == 0 {
                progress::file_done();
            }
        }
        let cut = plan.cut_after(position).max(header_len());
        let last = position + 1 == plan.order.len();
        if last || length.saturating_sub(cut) >= BATCH_BYTES || dirty.len() >= BATCH_FILES {
            // Everything taken from the part being cut must be on disk before it goes.
            for (_, file) in dirty.drain() {
                file.sync_all()?;
            }
            if cut < length {
                space::shrink(decoder.archive, cut)?;
                length = cut;
            }
        }
    }
    drop(decoder);
    drop(archive);

    // Every file at its exact size, then one rename publishes the folder.
    for (entry, ids) in header.entries.iter().zip(&plan.files) {
        if let Some(size) = entry.size
            && !ids.is_empty()
        {
            let file = OpenOptions::new()
                .write(true)
                .open(staging.join(&entry.path))?;
            if file.metadata()?.len() != size {
                file.set_len(size)?;
                file.sync_all()?;
            }
        }
    }
    sync_folder(staging);
    renamore::rename_exclusive(staging, &header.destination)?;
    if let Some(parent) = header.destination.parent() {
        sync_folder(parent);
    }
    fs::remove_file(archive_path)?;
    fs::remove_file(journal)?;
    Ok(())
}

fn open_output(path: &Path, holes: bool) -> io::Result<File> {
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(file) => {
            if holes {
                space::make_sparse(&file)?;
            }
            Ok(file)
        }
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            OpenOptions::new().write(true).open(path)
        }
        Err(error) => Err(error),
    }
}

fn write_at(file: &File, offset: u64, data: &[u8]) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        file.write_all_at(data, offset)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;
        let (mut offset, mut data) = (offset, data);
        while !data.is_empty() {
            let count = file.seek_write(data, offset)?;
            if count == 0 {
                return Err(ErrorKind::WriteZero.into());
            }
            data = &data[count..];
            offset += count as u64;
        }
        Ok(())
    }
}

struct Decoder<'a> {
    plan: &'a Plan,
    archive: &'a mut File,
    blocks: BlockDecoder,
    delta: Option<delta::DeltaDecoder>,
    bases: Bases,
    is_base: Vec<bool>,
}

impl Decoder<'_> {
    fn decoded(&mut self, id: usize) -> io::Result<Vec<u8>> {
        if let Some(data) = self.bases.get(id) {
            return Ok(data);
        }
        let chunk = self.plan.chunks[id];
        let mut payload = vec![0; chunk.stored as usize];
        self.archive.seek(SeekFrom::Start(chunk.start))?;
        self.archive.read_exact(&mut payload)?;
        let data = if chunk.base == NO_BASE {
            self.blocks.decode(
                Codec::Id(chunk.coding).coding()?,
                payload,
                chunk.size as usize,
            )?
        } else {
            let base = self.decoded(chunk.base as usize)?;
            if self.delta.is_none() {
                self.delta = Some(delta::DeltaDecoder::new()?);
            }
            self.delta
                .as_mut()
                .unwrap()
                .decode(&base, &payload, chunk.size as usize)?
        };
        if data.len() != chunk.size as usize || blake3::hash(&data).as_bytes()[..8] != chunk.check {
            return Err(invalid(format!(
                "chunk {id} does not match its digest; the archive changed after the extraction started, and nothing more was removed"
            )));
        }
        if self.is_base[id] {
            self.bases.keep(id, &data);
        }
        Ok(data)
    }
}

#[cfg(test)]
thread_local! {
    /// Tests stop a run after this many chunks, as a crash would.
    static STOP_AFTER: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
}

#[cfg(test)]
mod tests;
