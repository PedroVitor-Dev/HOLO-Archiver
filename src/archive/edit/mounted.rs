use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

use super::{
    Archive, CHUNK_MAX, canonical_archive_path, edit_protection, invalid, lock_archive,
    regular_file, split, unchanged,
};
use crate::archive::RandomReader;
pub(crate) use split::generations::Content as MountedContent;
use split::generations::{self, Writer};

pub(crate) enum MountedEntry<'a> {
    Directory,
    Original(usize),
    Changed {
        read: &'a mut dyn MountedContent,
        size: u64,
        original: Option<usize>,
    },
}

pub(crate) const MOUNT_FILE_LIMIT: u64 = CHUNK_MAX as u64 * (split::MAX_REFS as u64 - 1);

/// Holds the writer lock for the entire mount and pins the source of untouched entries.
pub(crate) struct MountEdit {
    path: PathBuf,
    dictionaries: Option<PathBuf>,
    expected: fs::Metadata,
    source: Archive<File>,
    writer: File,
    promote: bool,
    revision: u64,
    _lock: File,
}

impl MountEdit {
    pub(crate) fn open(
        path: &Path,
        dictionaries: Option<&Path>,
    ) -> io::Result<(Self, RandomReader<File>)> {
        let initial = regular_file(path)?;
        let path = canonical_archive_path(path)?;
        let lock = lock_archive(&path)?;
        let file = File::open(&path)?;
        let expected = file.metadata()?;
        unchanged(&initial, &expected)?;
        let mut source = Archive::open_with_dictionary_dir(file, dictionaries)?;
        edit_protection(&source)?;
        if source.format_version() == 7 && !source.header_intact {
            return Err(invalid(
                "heal the split archive before enabling incremental writes",
            ));
        }
        source.check_dictionary()?;
        let read_file = File::open(&path)?;
        let mut writer = File::options().read(true).write(true).open(&path)?;
        unchanged(&expected, &read_file.metadata()?)?;
        unchanged(&expected, &writer.metadata()?)?;
        writer.seek(SeekFrom::Start(5))?;
        let mut version = [0];
        writer.read_exact(&mut version)?;
        let read = RandomReader::new(Archive::open_with_dictionary_dir(read_file, dictionaries)?);
        Ok((
            Self {
                path,
                dictionaries: dictionaries.map(Path::to_path_buf),
                expected,
                source,
                writer,
                promote: version[0] != generations::MAGIC[5],
                revision: 0,
                _lock: lock,
            },
            read,
        ))
    }

    #[cfg(any(
        windows,
        target_os = "linux",
        all(target_os = "macos", feature = "macfuse")
    ))]
    pub(crate) fn scratch_path(&self) -> &Path {
        super::parent(&self.path)
    }

    #[cfg(any(
        windows,
        target_os = "linux",
        all(target_os = "macos", feature = "macfuse")
    ))]
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    #[cfg(any(
        windows,
        target_os = "linux",
        all(target_os = "macos", feature = "macfuse")
    ))]
    pub(crate) fn commit<'a>(
        &mut self,
        entries: impl IntoIterator<Item = (String, MountedEntry<'a>)>,
        folder: bool,
    ) -> io::Result<RandomReader<File>> {
        self.commit_with(entries, folder, || Ok(()))
    }

    fn commit_with<'a>(
        &mut self,
        entries: impl IntoIterator<Item = (String, MountedEntry<'a>)>,
        folder: bool,
        before_publish: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<RandomReader<File>> {
        unchanged(&self.expected, &regular_file(&self.path)?)?;
        let previous_end = self.source.end;
        let result: io::Result<_> = (|| {
            if self.expected.len() != previous_end {
                self.writer.set_len(previous_end)?;
            }
            let mut edit = Writer::new(
                &mut self.writer,
                &self.source.manifest,
                self.source.split.as_ref().expect("split container"),
                previous_end,
                folder,
            )?;
            for (path, entry) in entries {
                let file = match entry {
                    MountedEntry::Directory => None,
                    MountedEntry::Original(index) => Some(edit.preserve(index)?),
                    MountedEntry::Changed {
                        read,
                        size,
                        original,
                    } => Some(edit.change(&path, original, size, read)?),
                };
                edit.entry(path, file)?;
            }
            let (prepared, writer) = edit.prepare()?;
            let mut source = Archive::from_split(
                File::open(&self.path)?,
                previous_end,
                prepared.opened.clone(),
                self.dictionaries.as_deref(),
            )?;
            let mut read = Archive::from_split(
                File::open(&self.path)?,
                previous_end,
                prepared.opened.clone(),
                self.dictionaries.as_deref(),
            )?;
            before_publish()?;
            let end = prepared.publish(writer)?;
            source.end = end;
            read.end = end;
            Ok((source, read))
        })();
        if result.is_err() {
            // No complete commit record was written. The previous generation is still valid.
            let _ = self.writer.set_len(previous_end);
            if let Ok(metadata) = self.writer.metadata() {
                self.expected = metadata;
            }
        }
        let (source, read) = result?;
        self.source = source;
        self.revision += 1;
        Ok(RandomReader::new(read))
    }

    pub(crate) fn sync_publication(&mut self) -> io::Result<()> {
        self.writer.sync_all()?;
        if self.promote {
            // Change the advertised format only after the first new footer is durable.
            self.writer.seek(SeekFrom::Start(5))?;
            self.writer.write_all(&generations::MAGIC[5..])?;
            self.writer.sync_all()?;
            self.promote = false;
        }
        self.expected = self.writer.metadata()?;
        Ok(())
    }
}

#[cfg(any(
    windows,
    target_os = "linux",
    all(target_os = "macos", feature = "macfuse")
))]
pub(crate) fn mounted_path(path: &str) -> io::Result<String> {
    super::super::manifest::check_path(path)
}

pub(super) fn edit_generation(
    archive: &Path,
    name: &str,
    input: &Path,
    offset: Option<u64>,
    dictionaries: Option<&Path>,
) -> io::Result<()> {
    let (mut mount, reader) = MountEdit::open(archive, dictionaries)?;
    let entries = &mount.source.manifest.entries;
    let index = entries
        .iter()
        .position(|entry| entry.path == name && entry.file.is_some())
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    let old_size = entries[index].file.as_ref().unwrap().size;
    let folder = mount.source.manifest.folder;
    let expected = regular_file(input)?;
    let file = File::open(input)?;
    unchanged(&expected, &file.metadata()?)?;
    let identity = file.try_clone()?;
    let (size, range) = if let Some(start) = offset {
        let end = start
            .checked_add(expected.len())
            .filter(|&end| end <= old_size)
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "patch range exceeds the file")
            })?;
        if start == end {
            return Ok(());
        }
        (old_size, Some(start..end))
    } else {
        (expected.len(), None)
    };
    if size > MOUNT_FILE_LIMIT {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let mut data = FileChange {
        file,
        reader,
        index,
        range,
    };
    let mut data = Some(&mut data as &mut dyn MountedContent);
    let paths: Vec<_> = entries
        .iter()
        .map(|entry| (entry.path.clone(), entry.file.is_some()))
        .collect();
    let changes = paths.into_iter().enumerate().map(|(id, (path, file))| {
        let entry = if id == index {
            MountedEntry::Changed {
                read: data.take().unwrap(),
                size,
                original: offset.map(|_| index),
            }
        } else if file {
            MountedEntry::Original(id)
        } else {
            MountedEntry::Directory
        };
        (path, entry)
    });
    mount.commit_with(changes, folder, || {
        unchanged(&expected, &identity.metadata()?)?;
        unchanged(&expected, &regular_file(input)?)
    })?;
    mount.sync_publication()
}

struct FileChange {
    file: File,
    reader: RandomReader<File>,
    index: usize,
    range: Option<Range<u64>>,
}

impl MountedContent for FileChange {
    fn read_at(&mut self, offset: u64, bytes: &mut [u8]) -> io::Result<usize> {
        if let Some(range) = &self.range {
            let read = self.reader.read(self.index, offset, bytes)?;
            let from = range.start.max(offset);
            let to = range.end.min(offset + bytes.len() as u64);
            if from < to {
                self.file.seek(SeekFrom::Start(from - range.start))?;
                self.file
                    .read_exact(&mut bytes[(from - offset) as usize..(to - offset) as usize])?;
            }
            return Ok(read);
        }
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.read_exact(bytes)?;
        Ok(bytes.len())
    }

    fn unchanged(&self, offset: u64, length: usize) -> bool {
        self.range
            .as_ref()
            .is_some_and(|range| range.end <= offset || offset + length as u64 <= range.start)
    }
}
