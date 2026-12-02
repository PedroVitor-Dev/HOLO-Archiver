//! Transactional replacement for an entry in a split-format archive.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek};
use std::path::Path;

use fastcdc::v2020::StreamCDC;

use super::codec::{BlockEncoder, Coding, packed_signature};
use super::manifest::Entry;
use super::split::{self, SplitWriter};
use super::{
    Archive, ArchivedFile, CHUNK_AVG, CHUNK_MAX, CHUNK_MIN, Chunk, ChunkReader, GroupState,
    Manifest, invalid, parent,
};

/// Replace an existing file in an unindexed format 0.7 archive.
/// The original stays at its path until the verified replacement is published atomically.
pub fn replace_entry(
    archive: &Path,
    name: &str,
    replacement: &Path,
    dictionaries: Option<&Path>,
) -> io::Result<()> {
    replace_entry_before_commit(archive, name, replacement, dictionaries, || Ok(()))
}

fn replace_entry_before_commit(
    archive: &Path,
    name: &str,
    replacement: &Path,
    dictionaries: Option<&Path>,
    before_commit: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let initial = regular_file(archive)?;
    let archive = archive.canonicalize()?;
    let lock = lock_archive(&archive)?;
    let source = File::open(&archive)?;
    let original = source.metadata()?;
    unchanged(&initial, &original)?;
    let mut reader = Archive::open_with_dictionary_dir(source, dictionaries)?;
    let protection = reader
        .split
        .as_ref()
        .and_then(|layout| layout.geometry.protection())
        .ok_or_else(|| {
            io::Error::new(
                ErrorKind::Unsupported,
                "entry replacement requires format 0.7",
            )
        })?;
    if reader.has_semantic_index() {
        return Err(io::Error::new(
            ErrorKind::Unsupported,
            "entry replacement does not yet update the semantic index",
        ));
    }
    super::find_file(&reader.manifest, name)?;

    let replacement_meta = regular_file(replacement)?;
    let mut input = File::open(replacement)?;
    unchanged(&replacement_meta, &input.metadata()?)?;
    let mut staging = tempfile::NamedTempFile::new_in(parent(&archive))?;
    let sink = SplitWriter::new(staging.as_file_mut(), protection)?;
    let (manifest, mut chunks) = reader.parts();
    let mut edit = Edit::new(sink, manifest.folder)?;
    for entry in &manifest.entries {
        let file = match &entry.file {
            Some(_) if entry.path == name => {
                Some(edit.replacement(name, &mut input, replacement_meta.len())?)
            }
            Some(file) => {
                Some(edit.copy_file(&mut chunks, file, manifest.dictionary.as_deref())?)
            }
            None => None,
        };
        edit.manifest.entries.push(Entry {
            path: entry.path.clone(),
            file,
        });
    }
    unchanged(&replacement_meta, &input.metadata()?)?;
    unchanged(&replacement_meta, &regular_file(replacement)?)?;
    edit.finish()?;
    drop(reader);

    let mut candidate = Archive::open_with_dictionary_dir(staging.reopen()?, dictionaries)?;
    if candidate.verify()?.state() != GroupState::Intact {
        return Err(invalid(
            "replacement archive did not pass complete verification",
        ));
    }
    drop(candidate);
    staging.as_file().set_permissions(original.permissions())?;
    staging.as_file().sync_all()?;
    before_commit()?;
    unchanged(&original, &regular_file(&archive)?)?;
    staging.persist(&archive).map_err(|error| error.error)?;
    #[cfg(unix)]
    File::open(parent(&archive))?.sync_all()?;
    drop(lock);
    Ok(())
}

fn regular_file(path: &Path) -> io::Result<fs::Metadata> {
    let metadata = fs::symlink_metadata(path)?;
    let link = metadata.file_type().is_symlink();
    #[cfg(windows)]
    let link = {
        use std::os::windows::fs::MetadataExt;
        link || metadata.file_attributes() & 0x400 != 0
    };
    if !metadata.is_file() || link {
        return Err(invalid(
            "entry replacement requires regular files outside reparse points",
        ));
    }
    Ok(metadata)
}

fn unchanged(expected: &fs::Metadata, actual: &fs::Metadata) -> io::Result<()> {
    if expected.len() != actual.len() || expected.modified()? != actual.modified()? {
        return Err(invalid("a source file changed during replacement"));
    }
    Ok(())
}

fn lock_archive(archive: &Path) -> io::Result<File> {
    let mut path = archive.as_os_str().to_owned();
    path.push(".write.lock");
    let path = std::path::PathBuf::from(path);
    // Keep the lock file in place so all writers contend on the same filesystem object.
    match regular_file(&path) {
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    lock.try_lock().map_err(io::Error::from)?;
    Ok(lock)
}

struct Edit<'a> {
    sink: SplitWriter<'a>,
    manifest: Manifest,
    encoder: BlockEncoder<'static>,
    ids: HashMap<blake3::Hash, usize>,
    migrated: HashMap<usize, usize>,
    delta_depths: Vec<u8>,
    refs: usize,
}

impl<'a> Edit<'a> {
    fn new(sink: SplitWriter<'a>, folder: bool) -> io::Result<Self> {
        let mut encoder = BlockEncoder::new(None, 3)?;
        encoder.structured = true;
        Ok(Self {
            sink,
            manifest: Manifest {
                folder,
                chunks: Vec::new(),
                entries: Vec::new(),
                dictionary: None,
                protection_groups: None,
                index: None,
            },
            encoder,
            ids: HashMap::new(),
            migrated: HashMap::new(),
            delta_depths: Vec::new(),
            refs: 0,
        })
    }

    fn finish(self) -> io::Result<()> {
        let Self { sink, manifest, .. } = self;
        sink.finish(&manifest, None)?;
        Ok(())
    }

    fn count_reference(&mut self) -> io::Result<()> {
        self.refs += 1;
        if self.refs >= split::MAX_REFS {
            return Err(invalid("too many chunk references after replacement"));
        }
        Ok(())
    }

    fn push(
        &mut self,
        hash: blake3::Hash,
        size: usize,
        tag: super::codec::Codec,
        base: Option<usize>,
        payload: &[u8],
    ) -> io::Result<usize> {
        let id = self.manifest.chunks.len();
        if id == split::MAX_CHUNKS {
            return Err(invalid("too many unique chunks after replacement"));
        }
        self.sink.add(payload)?;
        self.delta_depths
            .push(base.map_or(0, |id| self.delta_depths[id] + 1));
        self.manifest.chunks.push(Chunk {
            offset: 0,
            stored: payload.len(),
            size,
            codec: tag,
            hash: hash.to_hex().to_string(),
            payload_hash: None,
            base,
        });
        self.ids.insert(hash, id);
        Ok(id)
    }

    fn encode(&mut self, name: &str, data: &[u8], packed: bool) -> io::Result<usize> {
        let hash = blake3::hash(data);
        if let Some(&id) = self.ids.get(&hash) {
            return Ok(id);
        }
        let (codec, payload) = self.encoder.encode(name, data, packed)?;
        self.push(hash, data.len(), codec.tag(), None, &payload)
    }

    fn replacement(
        &mut self,
        name: &str,
        input: &mut File,
        expected: u64,
    ) -> io::Result<ArchivedFile> {
        let mut hash = blake3::Hasher::new();
        let mut file = ArchivedFile {
            size: 0,
            hash: String::new(),
            chunks: Vec::new(),
        };
        let mut packed = false;
        for item in StreamCDC::new(
            input.take(expected.saturating_add(1)),
            CHUNK_MIN,
            CHUNK_AVG,
            CHUNK_MAX,
        ) {
            let data = item.map_err(io::Error::other)?.data;
            self.count_reference()?;
            if file.chunks.is_empty() {
                packed = packed_signature(&data);
            }
            file.size += data.len() as u64;
            if file.size > expected {
                return Err(invalid("replacement grew during the edit"));
            }
            hash.update(&data);
            file.chunks.push(self.encode(name, &data, packed)?);
        }
        if file.size != expected {
            return Err(invalid("replacement changed size during the edit"));
        }
        file.hash = hash.finalize().to_hex().to_string();
        Ok(file)
    }

    fn copy_file<R: Read + Seek>(
        &mut self,
        reader: &mut ChunkReader<'_, R>,
        file: &ArchivedFile,
        dictionary: Option<&str>,
    ) -> io::Result<ArchivedFile> {
        let mut chunks = Vec::with_capacity(file.chunks.len());
        for &old_id in &file.chunks {
            self.count_reference()?;
            if let Some(&id) = self.migrated.get(&old_id) {
                chunks.push(id);
                continue;
            }
            let old = &reader.chunks[old_id];
            let hash = blake3::Hash::from_hex(&old.hash).map_err(io::Error::other)?;
            let id = if let Some(&id) = self.ids.get(&hash) {
                id
            } else {
                let base = old
                    .base
                    .and_then(|id| self.migrated.get(&id).copied())
                    .filter(|&id| self.delta_depths[id] < super::delta::MAX_DEPTH);
                if old.base.is_some() && base.is_none() {
                    let data = reader.decoded_chunk(old_id)?;
                    self.encode("chunk.bin", &data, false)?
                } else {
                    let (payload, _) = reader
                        .recover(old_id)?
                        .required(&format!("chunk:{old_id}"))?;
                    if old.base.is_none() && old.codec.coding()? == Coding::ZstdDictionary {
                        self.manifest.dictionary = dictionary.map(str::to_owned);
                    }
                    self.push(hash, old.size, old.codec, base, &payload)?
                }
            };
            self.migrated.insert(old_id, id);
            chunks.push(id);
        }
        Ok(ArchivedFile {
            size: file.size,
            hash: file.hash.clone(),
            chunks,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::{Container, PackOptions, Protection, pack_path_with_options};

    #[test]
    fn publishes_an_edit_and_preserves_shared_content() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let folder = root.path().join("source");
        fs::create_dir(&folder)?;
        fs::create_dir(folder.join("empty"))?;
        let old = b"shared text\n".repeat(6000);
        fs::write(folder.join("a.txt"), &old)?;
        fs::write(folder.join("b.txt"), &old)?;
        let archive = root.path().join("data.holo");
        pack_path_with_options(
            &folder,
            &archive,
            PackOptions {
                container: Container::V07(Protection::High),
                ..PackOptions::default()
            },
        )?;
        let replacement = root.path().join("replacement.txt");
        let modified = "nova edição\n".repeat(6001);
        fs::write(&replacement, &modified)?;
        replace_entry(&archive, "a.txt", &replacement, None)?;

        let mut published = Archive::open(File::open(&archive)?)?;
        assert_eq!(published.protection(), Some(Protection::High));
        assert_eq!(published.verify()?.state(), GroupState::Intact);
        let output = root.path().join("restored");
        published.extract(&output)?;
        assert!(output.join("empty").is_dir());
        assert_eq!(fs::read(output.join("a.txt"))?, modified.as_bytes());
        assert_eq!(fs::read(output.join("b.txt"))?, old);
        Ok(())
    }

    #[test]
    fn failed_commit_and_competing_writer_leave_the_original() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let input = root.path().join("original.txt");
        fs::write(&input, b"old")?;
        let archive = root.path().join("file.holo");
        pack_path_with_options(
            &input,
            &archive,
            PackOptions {
                container: Container::V07(Protection::Normal),
                ..PackOptions::default()
            },
        )?;
        let original = fs::read(&archive)?;
        fs::write(&input, b"new bytes")?;
        let result = replace_entry_before_commit(&archive, "original.txt", &input, None, || {
            assert_eq!(fs::read(&archive)?, original);
            let conflict = replace_entry(&archive, "original.txt", &input, None).unwrap_err();
            assert_eq!(conflict.kind(), ErrorKind::WouldBlock);
            Err(io::Error::new(
                ErrorKind::Interrupted,
                "simulated failure before publish",
            ))
        });
        assert_eq!(result.unwrap_err().kind(), ErrorKind::Interrupted);
        assert_eq!(fs::read(&archive)?, original);

        let mut published = Archive::open(File::open(&archive)?)?;
        assert_eq!(published.verify()?.state(), GroupState::Intact);
        drop(published);
        replace_entry(&archive, "original.txt", &input, None)?;
        let mut published = Archive::open(File::open(&archive)?)?;
        let mut data = [0; 9];
        assert_eq!(published.read_range("original.txt", 0, &mut data)?, 9);
        assert_eq!(&data, b"new bytes");
        Ok(())
    }
}
