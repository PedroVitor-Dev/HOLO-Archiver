//! Explicit snapshots in the append-only format 0.8 catalog.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use fastcdc::v2020::StreamCDC;
use serde::{Deserialize, Serialize};

use super::edit::{canonical_archive_path, edit_protection, lock_archive, regular_file};
use super::split::{self, generations};
use super::writer::{checked_metadata, open_source, unchanged, walk_source};
use super::{Archive, ArchivedFile, CHUNK_AVG, CHUNK_MAX, CHUNK_MIN, HashMap, HashSet, invalid};

pub(super) const MAX_SNAPSHOTS: usize = 4096;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    /// Previous publication endpoint. Zero refers to the containing generation.
    pub(super) end: u64,
    /// Unix time in seconds. The state before the first explicit snapshot has no recorded date.
    pub timestamp: Option<u64>,
}

pub struct SnapshotAdded {
    pub id: usize,
    pub appended_bytes: u64,
}

pub(super) fn validate_catalog(catalog: &[Snapshot], base: usize, meta: usize) -> io::Result<()> {
    if catalog.is_empty() {
        return Ok(());
    }
    if !(2..=MAX_SNAPSHOTS).contains(&catalog.len()) {
        return Err(invalid("invalid snapshot catalog size"));
    }
    let mut last = 0;
    for (index, item) in catalog.iter().enumerate() {
        if (index == 0) != item.timestamp.is_none()
            || item
                .timestamp
                .is_some_and(|seconds| seconds > 253_402_300_799)
            || (item.end == 0 && index + 1 != catalog.len())
            || (item.end != 0
                && (item.end < base as u64 || item.end > meta as u64 || item.end <= last))
        {
            return Err(invalid("invalid snapshot catalog record"));
        }
        last = item.end;
    }
    Ok(())
}

impl<R: Read + Seek> Archive<R> {
    pub fn snapshots(&self) -> &[Snapshot] {
        self.split
            .as_ref()
            .and_then(|layout| layout.generation.as_ref())
            .map_or(&[], |layout| &layout.snapshots)
    }
}

pub fn open_snapshot(
    path: &Path,
    id: usize,
    dictionaries: Option<&Path>,
) -> io::Result<Archive<File>> {
    let current = Archive::open_with_dictionary_dir(File::open(path)?, dictionaries)?;
    let snapshot = id
        .checked_sub(1)
        .and_then(|index| current.snapshots().get(index))
        .ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, format!("snapshot {id} not found"))
        })?;
    if snapshot.end == 0 {
        return Ok(current);
    }
    let end = snapshot.end;
    let base = current
        .split
        .as_ref()
        .and_then(|layout| layout.generation.as_ref())
        .expect("snapshot catalog has a generation")
        .base_end();
    let mut source = current.source;
    let (opened, end) = generations::open_snapshot(&mut source, current.end, end, base)?;
    Archive::from_split(source, end, opened, dictionaries)
}

pub fn add_snapshot(
    archive: &Path,
    folder: &Path,
    dictionaries: Option<&Path>,
) -> io::Result<SnapshotAdded> {
    let folder_before = checked_metadata(folder)?;
    if !folder_before.is_dir() {
        return Err(invalid("snapshot source must be a directory"));
    }
    let initial = regular_file(archive)?;
    let archive = canonical_archive_path(archive)?;
    if archive.starts_with(fs::canonicalize(folder)?) {
        return Err(invalid("place the archive outside the source directory"));
    }
    let _lock = lock_archive(&archive)?;
    let mut output = File::options().read(true).write(true).open(&archive)?;
    unchanged(&initial, &output.metadata()?)?;
    let mut old = Archive::open_with_dictionary_dir(output.try_clone()?, dictionaries)?;
    edit_protection(&old)?;
    if old.format_version() == 7 && !old.header_intact {
        return Err(invalid("heal the split archive before adding snapshots"));
    }
    old.check_dictionary()?;
    if old.snapshots().len() >= MAX_SNAPSHOTS {
        return Err(invalid("snapshot catalog exceeds the format limit"));
    }
    let mut header = [0; 6];
    output.rewind()?;
    output.read_exact(&mut header)?;
    unchanged(&initial, &regular_file(&archive)?)?;
    let previous_end = old.end;
    let result = append(&mut output, &old, folder, &folder_before);
    let (id, end) = match result {
        Ok(result) => result,
        Err(error) => {
            let _ = output.set_len(previous_end);
            return Err(error);
        }
    };
    // After publication the new generation may be visible. Sync errors must not roll it back.
    output.sync_all()?;
    if header != *generations::MAGIC {
        output.seek(SeekFrom::Start(5))?;
        output.write_all(&generations::MAGIC[5..])?;
        output.sync_all()?;
    }
    Ok(SnapshotAdded {
        id,
        appended_bytes: end - previous_end,
    })
}

fn append(
    output: &mut File,
    previous: &Archive<File>,
    folder: &Path,
    folder_before: &fs::Metadata,
) -> io::Result<(usize, u64)> {
    let mut file_hashes = HashMap::new();
    let mut sizes = HashSet::new();
    let mut paths = HashMap::new();
    for (id, entry) in previous.manifest.entries.iter().enumerate() {
        if let Some(file) = &entry.file {
            if let Ok(hash) = blake3::Hash::from_hex(&file.hash) {
                file_hashes.insert(hash, id);
                sizes.insert(file.size);
            } else {
                paths.insert(entry.path.as_str(), id);
            }
        }
    }
    let mut chunks = HashMap::new();
    for (id, chunk) in previous.manifest.chunks.iter().enumerate() {
        chunks.insert(
            blake3::Hash::from_hex(&chunk.hash).map_err(io::Error::other)?,
            id,
        );
    }
    output.set_len(previous.end)?;
    let mut writer = generations::Writer::new(
        output,
        &previous.manifest,
        previous.split.as_ref().expect("supported layout"),
        previous.end,
        true,
    )?;

    let mut discovered = 0;
    walk_source(
        folder,
        "",
        folder_before,
        &mut discovered,
        split::MAX_ENTRIES,
        &mut |path, relative, directory| {
            let file = if directory {
                None
            } else {
                let (mut source, before) = open_source(path)?;
                let mut archived = None;
                if sizes.contains(&before.len()) {
                    let mut hash = blake3::Hasher::new();
                    let size = io::copy(
                        &mut (&mut source).take(before.len().saturating_add(1)),
                        &mut hash,
                    )?;
                    if size != before.len() {
                        return Err(invalid("source file size changed during snapshot"));
                    }
                    if let Some(&old) = file_hashes.get(&hash.finalize()) {
                        archived = Some(writer.preserve(old)?);
                    }
                    source.rewind()?;
                }
                if archived.is_none()
                    && let Some(&old) = paths.get(relative.as_str())
                {
                    let file = previous.manifest.entries[old]
                        .file
                        .as_ref()
                        .expect("file entry");
                    if file.size == before.len()
                        && let Some(hash) =
                            matching_hash(&mut source, file, &previous.manifest.chunks)?
                    {
                        let mut file = writer.preserve(old)?;
                        file.hash = hash.to_hex().to_string();
                        archived = Some(file);
                    }
                    source.rewind()?;
                }
                let file = match archived {
                    Some(file) => file,
                    None => {
                        encode_file(&mut source, before.len(), &relative, &mut writer, &chunks)?
                    }
                };
                unchanged(&before, &source.metadata()?)?;
                unchanged(&before, &checked_metadata(path)?)?;
                Some(file)
            };
            writer.entry(relative, file)
        },
    )?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs();
    let id = writer.mark_snapshot(timestamp)?;
    let (prepared, output) = writer.prepare()?;
    Ok((id, prepared.publish(output)?))
}

fn matching_hash(
    source: &mut File,
    file: &ArchivedFile,
    chunks: &[super::Chunk],
) -> io::Result<Option<blake3::Hash>> {
    let mut buffer = vec![0; CHUNK_MAX];
    let mut hash = blake3::Hasher::new();
    for &id in &file.chunks {
        let chunk = &chunks[id];
        let bytes = &mut buffer[..chunk.size];
        source.read_exact(bytes)?;
        if blake3::hash(bytes).to_hex().as_str() != chunk.hash {
            return Ok(None);
        }
        hash.update(bytes);
    }
    Ok(Some(hash.finalize()))
}

fn encode_file(
    source: &mut File,
    expected: u64,
    relative: &str,
    writer: &mut generations::Writer<'_>,
    previous: &HashMap<blake3::Hash, usize>,
) -> io::Result<ArchivedFile> {
    let mut file = ArchivedFile {
        size: 0,
        hash: String::new(),
        chunks: Vec::new(),
    };
    let mut hash = blake3::Hasher::new();
    for block in StreamCDC::new(
        source.take(expected.saturating_add(1)),
        CHUNK_MIN,
        CHUNK_AVG,
        CHUNK_MAX,
    ) {
        let block = block.map_err(io::Error::other)?;
        file.size += block.data.len() as u64;
        if file.size > expected {
            return Err(invalid("source file grew during snapshot"));
        }
        hash.update(&block.data);
        writer.snapshot_block(relative, &block.data, previous, &mut file)?;
    }
    if file.size != expected {
        return Err(invalid("source file size changed during snapshot"));
    }
    file.hash = hash.finalize().to_hex().to_string();
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::{
        Container, GroupState, PackOptions, Protection, pack_path_with_options, patch_entry,
    };

    #[test]
    fn reuses_an_unchanged_tree_and_restores_every_explicit_version() -> io::Result<()> {
        let work = tempfile::tempdir()?;
        let folder = work.path().join("projeto");
        fs::create_dir(&folder)?;
        let large = (0..1_048_576_u32)
            .scan(623_u32, |state, _| {
                *state ^= *state << 13;
                *state ^= *state >> 17;
                *state ^= *state << 5;
                Some(*state as u8)
            })
            .collect::<Vec<_>>();
        fs::write(folder.join("grande.bin"), &large)?;
        fs::write(folder.join("versao.txt"), b"v1")?;
        fs::write(folder.join("remover.txt"), b"entrada inicial")?;
        let path = work.path().join("projeto.holo");
        pack_path_with_options(
            &folder,
            &path,
            PackOptions {
                container: Container::V07(Protection::Normal),
                ..PackOptions::default()
            },
        )?;

        fs::rename(folder.join("grande.bin"), folder.join("renomeado.bin"))?;
        fs::remove_file(folder.join("remover.txt"))?;
        fs::create_dir(folder.join("pasta vazia"))?;
        fs::write(folder.join("versao.txt"), b"v2")?;
        let first = add_snapshot(&path, &folder, None)?;
        assert_eq!(first.id, 2);
        assert!(
            first.appended_bytes < 32 * 1024,
            "unchanged binary was rewritten"
        );

        let patch = work.path().join("patch");
        fs::write(&patch, b"!")?;
        patch_entry(&path, "versao.txt", 1, &patch, None)?;
        let old = work.path().join("anterior");
        open_snapshot(&path, 2, None)?.extract_directory(&old)?;
        assert_eq!(fs::read(old.join("versao.txt"))?, b"v2");

        fs::write(folder.join("versao.txt"), b"v3")?;
        assert_eq!(add_snapshot(&path, &folder, None)?.id, 3);
        let mut latest = Archive::open(File::open(&path)?)?;
        assert_eq!(latest.snapshots().len(), 3);
        assert_eq!(latest.snapshots()[0].timestamp, None);
        assert!(latest.snapshots()[2].timestamp.is_some());
        assert_eq!(latest.verify()?.state(), GroupState::Intact);
        let original = work.path().join("original");
        open_snapshot(&path, 1, None)?.extract_directory(&original)?;
        assert_eq!(fs::read(original.join("grande.bin"))?, large);
        assert_eq!(fs::read(original.join("versao.txt"))?, b"v1");
        assert_eq!(fs::read(original.join("remover.txt"))?, b"entrada inicial");
        assert!(!original.join("pasta vazia").exists());
        assert_eq!(fs::read(old.join("renomeado.bin"))?, large);
        assert!(!old.join("remover.txt").exists());
        assert!(old.join("pasta vazia").is_dir());
        let third = work.path().join("terceiro");
        open_snapshot(&path, 3, None)?.extract_directory(&third)?;
        assert_eq!(fs::read(third.join("versao.txt"))?, b"v3");
        assert!(open_snapshot(&path, 4, None).is_err());
        assert!(latest.heal(&work.path().join("flattened.holo")).is_err());
        Ok(())
    }

    #[test]
    fn a_torn_snapshot_does_not_change_the_previous_catalog() -> io::Result<()> {
        let work = tempfile::tempdir()?;
        let folder = work.path().join("source");
        fs::create_dir(&folder)?;
        let input = folder.join("file");
        fs::write(&input, b"before")?;
        let path = work.path().join("archive.holo");
        pack_path_with_options(
            &folder,
            &path,
            PackOptions {
                container: Container::V08(Protection::Normal),
                ..PackOptions::default()
            },
        )?;
        fs::write(&input, b"complete")?;
        add_snapshot(&path, &folder, None)?;
        fs::write(&input, b"torn")?;
        add_snapshot(&path, &folder, None)?;
        let bytes = fs::metadata(&path)?.len();
        File::options()
            .write(true)
            .open(&path)?
            .set_len(bytes - 144)?;
        let mut archive = Archive::open(File::open(&path)?)?;
        assert_eq!(archive.snapshots().len(), 2);
        assert_eq!(archive.verify()?.state(), GroupState::Recovered);
        let before = work.path().join("last-good");
        open_snapshot(&path, 2, None)?.extract_directory(&before)?;
        assert_eq!(fs::read(before.join("file"))?, b"complete");

        let lock = lock_archive(&canonical_archive_path(&path)?)?;
        assert!(add_snapshot(&path, &folder, None).is_err());
        drop(lock);
        assert_eq!(fs::metadata(&path)?.len(), bytes - 144);
        assert_eq!(add_snapshot(&path, &folder, None)?.id, 3);
        Ok(())
    }
}
