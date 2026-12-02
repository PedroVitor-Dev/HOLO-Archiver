use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use super::{
    Archive, CHUNK_MAX, Edit, Entry, SplitWriter, edit_protection, invalid, lock_archive, parent,
    publish, regular_file, split, staging_file, unchanged, validate_staging,
};
use crate::archive::RandomReader;

pub(crate) enum MountedEntry<'a> {
    Directory,
    Original(usize),
    Changed { read: &'a mut dyn Read, size: u64 },
}

pub(crate) const MOUNT_FILE_LIMIT: u64 = CHUNK_MAX as u64 * (split::MAX_REFS as u64 - 1);

/// Holds the writer lock for the entire mount and pins the source of untouched entries.
pub(crate) struct MountEdit {
    path: PathBuf,
    dictionaries: Option<PathBuf>,
    expected: fs::Metadata,
    source: Archive<File>,
    repairs: File,
    protection: split::Protection,
    revision: u64,
    _lock: File,
}

impl MountEdit {
    pub(crate) fn open(
        path: &Path,
        dictionaries: Option<&Path>,
    ) -> io::Result<(Self, RandomReader<File>)> {
        let initial = regular_file(path)?;
        let path = path.canonicalize()?;
        let lock = lock_archive(&path)?;
        let file = File::open(&path)?;
        let expected = file.metadata()?;
        unchanged(&initial, &expected)?;
        let mut source = Archive::open_with_dictionary_dir(file, dictionaries)?;
        let protection = edit_protection(&source)?;
        source.check_dictionary()?;
        let read_file = File::open(&path)?;
        let repairs = File::open(&path)?;
        unchanged(&expected, &read_file.metadata()?)?;
        unchanged(&expected, &repairs.metadata()?)?;
        let read = RandomReader::new(Archive::open_with_dictionary_dir(read_file, dictionaries)?);
        Ok((
            Self {
                path,
                dictionaries: dictionaries.map(Path::to_path_buf),
                expected,
                source,
                repairs,
                protection,
                revision: 0,
                _lock: lock,
            },
            read,
        ))
    }

    pub(crate) fn scratch_path(&self) -> &Path {
        parent(&self.path)
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn commit<'a>(
        &mut self,
        entries: impl IntoIterator<Item = (String, MountedEntry<'a>)>,
        folder: bool,
    ) -> io::Result<RandomReader<File>> {
        unchanged(&self.expected, &regular_file(&self.path)?)?;
        let mut staging = staging_file(parent(&self.path))?;
        let mut sink = SplitWriter::new(staging.as_file_mut(), self.protection)?;
        let source_length = self.source.end;
        let (original, mut chunks) = self.source.parts();
        sink.reuse_repairs(
            chunks.split.expect("split container"),
            self.repairs.try_clone()?,
            source_length,
        );
        let mut edit = Edit::new(sink, folder)?;
        for (path, entry) in entries {
            if edit.manifest.entries.len() >= split::MAX_ENTRIES {
                return Err(invalid("too many entries after the edit"));
            }
            let file = match entry {
                MountedEntry::Directory => None,
                MountedEntry::Original(index) => {
                    let file = original.entries[index].file.as_ref().expect("file entry");
                    Some(edit.copy_file(&mut chunks, file, original.dictionary.as_deref())?)
                }
                MountedEntry::Changed { read, size } => Some(edit.replacement(&path, read, size)?),
            };
            edit.manifest.entries.push(Entry { path, file });
        }
        edit.finish()?;
        let source = validate_staging(&staging, self.dictionaries.as_deref(), &self.expected)?;
        let repairs = staging.reopen()?;
        let next_reader = RandomReader::new(Archive::open_with_dictionary_dir(
            staging.reopen()?,
            self.dictionaries.as_deref(),
        )?);
        let next = staging.as_file().metadata()?;
        unchanged(&self.expected, &regular_file(&self.path)?)?;
        publish(staging, &self.path)?;
        self.expected = next;
        self.source = source;
        self.repairs = repairs;
        self.revision += 1;
        Ok(next_reader)
    }

    pub(crate) fn sync_directory(&self) -> io::Result<()> {
        #[cfg(unix)]
        File::open(parent(&self.path))?.sync_all()?;
        Ok(())
    }
}

pub(crate) fn mounted_path(path: &str) -> io::Result<String> {
    super::super::manifest::check_path(path)
}
