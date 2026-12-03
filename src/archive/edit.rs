//! Transactional replacement for an entry in a split-format archive.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek};
use std::path::{Path, PathBuf};

use fastcdc::v2020::StreamCDC;

use super::codec::{BlockEncoder, Coding, packed_signature};
use super::manifest::Entry;
use super::split::{self, SplitWriter};
use super::{
    Archive, ArchivedFile, CHUNK_AVG, CHUNK_MAX, CHUNK_MIN, Chunk, ChunkReader, GroupState,
    Manifest, invalid, parent,
};

mod mounted;
#[cfg(any(
    windows,
    target_os = "linux",
    all(target_os = "macos", feature = "macfuse")
))]
pub(crate) use mounted::{MOUNT_FILE_LIMIT, MountEdit, MountedContent, MountedEntry, mounted_path};

/// Replace an existing file in an unindexed format 0.7 or 0.8 archive.
pub fn replace_entry(
    archive: &Path,
    name: &str,
    replacement: &Path,
    dictionaries: Option<&Path>,
) -> io::Result<()> {
    if uses_generations(archive)? {
        return mounted::edit_generation(archive, name, replacement, None, dictionaries);
    }
    edit_entry(archive, name, replacement, None, dictionaries, || Ok(()))
}

/// Overwrite bytes in an existing entry without changing its length.
pub fn patch_entry(
    archive: &Path,
    name: &str,
    offset: u64,
    patch: &Path,
    dictionaries: Option<&Path>,
) -> io::Result<()> {
    if uses_generations(archive)? {
        return mounted::edit_generation(archive, name, patch, Some(offset), dictionaries);
    }
    edit_entry(archive, name, patch, Some(offset), dictionaries, || Ok(()))
}

fn uses_generations(path: &Path) -> io::Result<bool> {
    regular_file(path)?;
    let mut magic = [0; 6];
    match File::open(path)?.read_exact(&mut magic) {
        Ok(()) => Ok(&magic == split::generations::MAGIC),
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(error),
    }
}

fn edit_entry(
    archive: &Path,
    name: &str,
    replacement: &Path,
    offset: Option<u64>,
    dictionaries: Option<&Path>,
    before_commit: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let initial = regular_file(archive)?;
    let archive = canonical_archive_path(archive)?;
    let lock = lock_archive(&archive)?;
    let source = File::open(&archive)?;
    let original = source.metadata()?;
    unchanged(&initial, &original)?;
    let mut reader = Archive::open_with_dictionary_dir(source, dictionaries)?;
    let protection = edit_protection(&reader)?;
    super::find_file(&reader.manifest, name)?;

    let replacement_meta = regular_file(replacement)?;
    let mut input = File::open(replacement)?;
    unchanged(&replacement_meta, &input.metadata()?)?;
    let mut staging = staging_file(parent(&archive))?;
    let mut sink = SplitWriter::new(staging.as_file_mut(), protection)?;
    let repair_source = File::open(&archive)?;
    unchanged(&original, &repair_source.metadata()?)?;
    let (manifest, mut chunks) = reader.parts();
    sink.reuse_repairs(
        chunks.split.expect("split container"),
        repair_source,
        original.len(),
    );
    let mut edit = Edit::new(sink, manifest.folder)?;
    for entry in &manifest.entries {
        let file = match &entry.file {
            Some(file) if entry.path == name && offset.is_some() => {
                let patch = Patch {
                    input: &mut input,
                    offset: offset.unwrap(),
                    length: replacement_meta.len(),
                };
                Some(edit.patch(
                    &mut chunks,
                    file,
                    manifest.dictionary.as_deref(),
                    name,
                    patch,
                )?)
            }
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

    validate_staging(&staging, dictionaries, &original)?;
    before_commit()?;
    unchanged(&original, &regular_file(&archive)?)?;
    publish(staging, &archive)?;
    #[cfg(unix)]
    File::open(parent(&archive))?.sync_all()?;
    drop(lock);
    Ok(())
}

pub(super) fn edit_protection(reader: &Archive<File>) -> io::Result<split::Protection> {
    if reader.has_semantic_index() {
        return Err(io::Error::new(
            ErrorKind::Unsupported,
            "archive editing does not yet update the semantic index",
        ));
    }
    reader
        .split
        .as_ref()
        .and_then(|layout| layout.geometry.protection())
        .ok_or_else(|| {
            io::Error::new(
                ErrorKind::Unsupported,
                "archive editing requires format 0.7",
            )
        })
}

fn validate_staging(
    staging: &tempfile::NamedTempFile,
    dictionaries: Option<&Path>,
    original: &fs::Metadata,
) -> io::Result<Archive<File>> {
    let mut candidate = Archive::open_with_dictionary_dir(staging.reopen()?, dictionaries)?;
    if candidate.verify()?.state() != GroupState::Intact {
        return Err(invalid("edited archive did not pass complete verification"));
    }
    staging.as_file().set_permissions(original.permissions())?;
    staging.as_file().sync_all()?;
    Ok(candidate)
}

#[cfg(not(windows))]
fn staging_file(directory: &Path) -> io::Result<tempfile::NamedTempFile> {
    tempfile::NamedTempFile::new_in(directory)
}

#[cfg(not(windows))]
fn publish(staging: tempfile::NamedTempFile, destination: &Path) -> io::Result<()> {
    staging.persist(destination).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(windows)]
fn staging_file(directory: &Path) -> io::Result<tempfile::NamedTempFile> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
    use windows_sys::Win32::Storage::FileSystem::DELETE;

    tempfile::Builder::new().make_in(directory, |path| {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .access_mode(GENERIC_READ | GENERIC_WRITE | DELETE)
            .open(path)
    })
}

#[cfg(windows)]
fn publish(mut staging: tempfile::NamedTempFile, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{
        ERROR_INVALID_FUNCTION, ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_RENAME_INFO, FileRenameInfoEx, SetFileInformationByHandle,
    };
    use windows_sys::Win32::System::WindowsProgramming::{
        FILE_RENAME_FLAG_POSIX_SEMANTICS, FILE_RENAME_FLAG_REPLACE_IF_EXISTS,
    };

    let name: Vec<u16> = destination.as_os_str().encode_wide().collect();
    let size = size_of::<FILE_RENAME_INFO>() + name.len() * size_of::<u16>();
    let mut buffer = vec![0usize; size.div_ceil(size_of::<usize>())];
    let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: the allocation is aligned for the header and includes space for the UTF-16 name.
    // Its contents and the staging handle stay alive for this synchronous call.
    let renamed = unsafe {
        (*info).Anonymous.Flags =
            FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS;
        (*info).FileNameLength = (name.len() * size_of::<u16>()) as u32;
        std::ptr::addr_of_mut!((*info).FileName)
            .cast::<u16>()
            .copy_from_nonoverlapping(name.as_ptr(), name.len());
        SetFileInformationByHandle(
            staging.as_file().as_raw_handle(),
            FileRenameInfoEx,
            info.cast(),
            size as u32,
        )
    };
    if renamed != 0 {
        staging.disable_cleanup(true);
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if matches!(
        error.raw_os_error().map(|code| code as u32),
        Some(ERROR_INVALID_FUNCTION | ERROR_INVALID_PARAMETER | ERROR_NOT_SUPPORTED)
    ) {
        staging.persist(destination).map_err(|error| error.error)?;
        return Ok(());
    }
    Err(error)
}

pub(super) fn regular_file(path: &Path) -> io::Result<fs::Metadata> {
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

pub(super) fn canonical_archive_path(path: &Path) -> io::Result<PathBuf> {
    let canonical = path.canonicalize();
    #[cfg(windows)]
    if canonical.as_ref().is_err_and(|error| {
        error.raw_os_error()
            == Some(windows_sys::Win32::Foundation::ERROR_UNRECOGNIZED_VOLUME as i32)
    }) {
        // Windows virtual volumes can omit GetFinalPathNameByHandle. Reject reparse-point
        // aliases before deriving the writer's sidecar path on such a volume.
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        let absolute = std::path::absolute(path)?;
        for ancestor in absolute.ancestors() {
            if fs::symlink_metadata(ancestor)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
            {
                return Err(invalid(
                    "cannot resolve archive path through a reparse point",
                ));
            }
        }
        return Ok(absolute);
    }
    canonical
}

fn unchanged(expected: &fs::Metadata, actual: &fs::Metadata) -> io::Result<()> {
    if expected.len() != actual.len() || expected.modified()? != actual.modified()? {
        return Err(invalid("a source file changed during replacement"));
    }
    Ok(())
}

pub(super) fn lock_archive(archive: &Path) -> io::Result<File> {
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

struct Patch<'a> {
    input: &'a mut File,
    offset: u64,
    length: u64,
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
        self.finish_index(None)
    }

    fn finish_index(self, index: Option<&[u8]>) -> io::Result<()> {
        let Self { sink, manifest, .. } = self;
        sink.finish(&manifest, index)?;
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
        input: &mut dyn Read,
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

    fn copy_chunk<R: Read + Seek>(
        &mut self,
        reader: &mut ChunkReader<'_, R>,
        old_id: usize,
        dictionary: Option<&str>,
    ) -> io::Result<usize> {
        if let Some(&id) = self.migrated.get(&old_id) {
            return Ok(id);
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
        Ok(id)
    }
    fn patch<R: Read + Seek>(
        &mut self,
        reader: &mut ChunkReader<'_, R>,
        file: &ArchivedFile,
        dictionary: Option<&str>,
        name: &str,
        patch: Patch<'_>,
    ) -> io::Result<ArchivedFile> {
        let end = patch
            .offset
            .checked_add(patch.length)
            .filter(|&end| end <= file.size)
            .ok_or_else(|| {
                io::Error::new(ErrorKind::InvalidInput, "patch range exceeds the file")
            })?;
        let mut digest = blake3::Hasher::new();
        let mut chunks = Vec::with_capacity(file.chunks.len());
        let mut start = 0;
        for &old_id in &file.chunks {
            self.count_reference()?;
            let stop = start + reader.chunks[old_id].size as u64;
            let from = start.max(patch.offset);
            let to = stop.min(end);
            let mut data = reader.decoded_chunk(old_id)?;
            let id = if from < to {
                patch
                    .input
                    .read_exact(&mut data[(from - start) as usize..(to - start) as usize])?;
                self.encode(name, &data, packed_signature(&data))?
            } else {
                self.copy_chunk(reader, old_id, dictionary)?
            };
            digest.update(&data);
            chunks.push(id);
            start = stop;
        }
        Ok(ArchivedFile {
            size: file.size,
            hash: digest.finalize().to_hex().to_string(),
            chunks,
        })
    }

    fn copy_file<R: Read + Seek>(
        &mut self,
        reader: &mut ChunkReader<'_, R>,
        file: &ArchivedFile,
        dictionary: Option<&str>,
    ) -> io::Result<ArchivedFile> {
        let mut chunks = Vec::with_capacity(file.chunks.len());
        let mut digest = file.hash.is_empty().then(blake3::Hasher::new);
        for &old_id in &file.chunks {
            self.count_reference()?;
            if let Some(digest) = &mut digest {
                digest.update(&reader.decoded_chunk(old_id)?);
            }
            chunks.push(self.copy_chunk(reader, old_id, dictionary)?);
        }
        Ok(ArchivedFile {
            size: file.size,
            hash: digest.map_or_else(
                || file.hash.clone(),
                |digest| digest.finalize().to_hex().to_string(),
            ),
            chunks,
        })
    }
}

pub(super) fn flatten<R: Read + Seek>(
    sink: SplitWriter<'_>,
    manifest: &Manifest,
    chunks: &mut ChunkReader<'_, R>,
    index: Option<&[u8]>,
) -> io::Result<()> {
    let mut edit = Edit::new(sink, manifest.folder)?;
    for entry in &manifest.entries {
        let file = entry
            .file
            .as_ref()
            .map(|file| edit.copy_file(chunks, file, manifest.dictionary.as_deref()))
            .transpose()?;
        edit.manifest.entries.push(Entry {
            path: entry.path.clone(),
            file,
        });
    }
    edit.finish_index(index)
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
    fn patch_crosses_a_chunk_boundary_without_changing_shared_file() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let input = root.path().join("input");
        fs::create_dir(&input)?;
        let old = vec![b'x'; 3 * CHUNK_MAX];
        fs::write(input.join("a.txt"), &old)?;
        fs::write(input.join("b.txt"), &old)?;
        let archive = root.path().join("data.holo");
        pack_path_with_options(
            &input,
            &archive,
            PackOptions {
                container: Container::V07(Protection::Normal),
                ..PackOptions::default()
            },
        )?;
        let source = Archive::open(File::open(&archive)?)?;
        let file = super::super::find_file(&source.manifest, "a.txt")?;
        assert!(file.chunks.len() > 1);
        let boundary = source.manifest.chunks[file.chunks[0]].size;
        drop(source);
        let patch = root.path().join("patch.bin");
        let changed = b"HELLO-HOLO";
        fs::write(&patch, changed)?;
        let original = fs::read(&archive)?;
        assert_eq!(
            patch_entry(&archive, "a.txt", u64::MAX, &patch, None)
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidInput
        );
        assert_eq!(fs::read(&archive)?, original);
        patch_entry(&archive, "a.txt", (boundary - 5) as u64, &patch, None)?;

        let mut published = Archive::open(File::open(archive)?)?;
        let mut bytes = vec![0; old.len()];
        assert_eq!(published.read_range("b.txt", 0, &mut bytes)?, old.len());
        assert_eq!(bytes, old);
        assert_eq!(published.read_range("a.txt", 0, &mut bytes)?, old.len());
        let mut expected = old;
        expected[boundary - 5..boundary + 5].copy_from_slice(changed);
        assert_eq!(bytes, expected);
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
        let result = edit_entry(&archive, "original.txt", &input, None, None, || {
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

    #[test]
    fn killed_before_publication_keeps_the_archive_and_allows_retry() -> io::Result<()> {
        const WORK: &str = "HOLO_EDIT_CRASH_TEST_DIRECTORY";
        if let Some(work) = std::env::var_os(WORK) {
            let work = std::path::PathBuf::from(work);
            return edit_entry(
                &work.join("data.holo"),
                "original.txt",
                &work.join("original.txt"),
                None,
                None,
                || {
                    fs::write(work.join("ready"), [])?;
                    // The parent terminates this process while the verified generation is staged.
                    loop {
                        std::thread::park();
                    }
                },
            );
        }

        use std::process::Command;
        use std::time::{Duration, Instant};

        let work = tempfile::tempdir()?;
        let input = work.path().join("original.txt");
        let archive = work.path().join("data.holo");
        let ready = work.path().join("ready");
        fs::write(&input, b"old generation")?;
        pack_path_with_options(
            &input,
            &archive,
            PackOptions {
                container: Container::V07(Protection::Normal),
                ..PackOptions::default()
            },
        )?;
        let original = fs::read(&archive)?;
        fs::write(&input, b"new generation")?;

        let mut child = Command::new(std::env::current_exe()?)
            .arg("--exact")
            .arg("archive::edit::tests::killed_before_publication_keeps_the_archive_and_allows_retry")
            .env(WORK, work.path())
            .spawn()?;
        let deadline = Instant::now() + Duration::from_secs(15);
        let staged = loop {
            if ready.is_file() {
                break true;
            }
            if child.try_wait()?.is_some() || Instant::now() >= deadline {
                break false;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let killed = child.kill();
        let status = child.wait()?;
        assert!(staged, "child did not finish staging: {status}");
        killed?;
        assert!(!status.success());
        assert_eq!(fs::read(&archive)?, original);
        let mut reader = Archive::open(File::open(&archive)?)?;
        assert_eq!(reader.verify()?.state(), GroupState::Intact);
        drop(reader);

        replace_entry(&archive, "original.txt", &input, None)?;
        let mut reader = Archive::open(File::open(archive)?)?;
        let mut bytes = [0; 14];
        assert_eq!(
            reader.read_range("original.txt", 0, &mut bytes)?,
            bytes.len()
        );
        assert_eq!(&bytes, b"new generation");
        assert_eq!(reader.verify()?.state(), GroupState::Intact);
        Ok(())
    }
}
