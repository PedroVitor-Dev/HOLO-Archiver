//! Shared writable namespace and sparse copy-on-write data for the native mounts.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use super::ROOT;
use crate::archive::{
    MOUNT_FILE_LIMIT, MountEdit, MountedContent, MountedEntry, RandomReader, mounted_path,
};

const BLOCK: u64 = 64 * 1024;
type Reader = Arc<Mutex<RandomReader<File>>>;

#[derive(Clone, Copy)]
pub(super) struct OpenFile(u64);

impl OpenFile {
    pub fn from_raw(raw: u64) -> Option<Self> {
        (raw >= 2).then_some(Self(raw))
    }

    pub fn raw(self) -> u64 {
        self.0
    }

    pub fn id(self) -> usize {
        ((self.0 >> 1) - 1) as usize
    }

    fn writable(self) -> bool {
        self.0 & 1 != 0
    }
}

pub(super) struct Attributes {
    pub size: Option<u64>,
    pub modified: SystemTime,
    pub linked: bool,
    pub mode: u16,
}

pub(super) enum RemovalError {
    Request(io::Error),
    Publication {
        error: io::Error,
        #[cfg(windows)]
        published: bool,
    },
}

impl From<io::Error> for RemovalError {
    fn from(error: io::Error) -> Self {
        Self::Request(error)
    }
}

impl From<RemovalError> for io::Error {
    fn from(failure: RemovalError) -> Self {
        match failure {
            RemovalError::Request(error) => error,
            RemovalError::Publication { error, .. } => error,
        }
    }
}

struct Node {
    parent: usize,
    name: String,
    linked: bool,
    opens: usize,
    modified: SystemTime,
    mode: u16,
    kind: Kind,
}

enum Kind {
    Directory(BTreeMap<String, usize>),
    File(Box<Data>),
}

pub(super) struct Writable {
    transaction: MountEdit,
    nodes: Vec<Option<Node>>,
    folder: bool,
    insensitive: bool,
    dirty: bool,
    needs_sync: bool,
    writers: usize,
}

impl Writable {
    pub fn open(path: &Path, dictionaries: Option<&Path>, insensitive: bool) -> io::Result<Self> {
        let (transaction, reader) = MountEdit::open(path, dictionaries)?;
        let modified = path.metadata()?.modified().unwrap_or(UNIX_EPOCH);
        let entries: Vec<_> = reader
            .entries()
            .map(|entry| (entry.path.to_owned(), entry.size))
            .collect();
        let folder = reader.is_folder();
        let reader = Arc::new(Mutex::new(reader));
        let mut volume = Self {
            transaction,
            folder,
            nodes: vec![Some(Node {
                parent: ROOT,
                name: String::new(),
                linked: true,
                opens: 0,
                modified,
                mode: 0o700,
                kind: Kind::Directory(BTreeMap::new()),
            })],
            insensitive,
            dirty: false,
            needs_sync: false,
            writers: 0,
        };
        for (index, (path, size)) in entries.into_iter().enumerate() {
            let mut parent = ROOT;
            let mut names = path.split('/').peekable();
            while let Some(name) = names.next() {
                let file = size.filter(|_| names.peek().is_none());
                parent = match volume.child(parent, name)? {
                    Some(id) if file.is_none() && volume.node(id)?.name == name => {
                        volume.directory(id)?;
                        id
                    }
                    Some(_) => return Err(ErrorKind::AlreadyExists.into()),
                    None => volume.insert(
                        parent,
                        name,
                        file.map(|size| Data::new(Some((index, reader.clone())), size)),
                        modified,
                    )?,
                };
            }
        }
        Ok(volume)
    }

    fn node(&self, id: usize) -> io::Result<&Node> {
        self.nodes
            .get(id)
            .and_then(Option::as_ref)
            .ok_or_else(|| ErrorKind::NotFound.into())
    }

    fn node_mut(&mut self, id: usize) -> io::Result<&mut Node> {
        self.nodes
            .get_mut(id)
            .and_then(Option::as_mut)
            .ok_or_else(|| ErrorKind::NotFound.into())
    }

    fn directory(&self, id: usize) -> io::Result<&BTreeMap<String, usize>> {
        match &self.node(id)?.kind {
            Kind::Directory(children) => Ok(children),
            Kind::File(_) => Err(ErrorKind::NotADirectory.into()),
        }
    }

    fn directory_mut(&mut self, id: usize) -> &mut BTreeMap<String, usize> {
        let Kind::Directory(children) = &mut self.nodes[id].as_mut().unwrap().kind else {
            unreachable!("validated parent directory")
        };
        children
    }

    fn key(&self, name: &str) -> io::Result<String> {
        if name.contains('/') {
            return Err(ErrorKind::InvalidInput.into());
        }
        let folded = mounted_path(name).map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
        Ok(if self.insensitive {
            folded
        } else {
            name.to_owned()
        })
    }

    pub fn child(&self, parent: usize, name: &str) -> io::Result<Option<usize>> {
        let children = self.directory(parent)?;
        match name {
            "." => Ok(Some(parent)),
            ".." => Ok(Some(self.node(parent)?.parent)),
            _ => Ok(children.get(&self.key(name)?).copied()),
        }
    }

    #[cfg(windows)]
    pub fn lookup(&self, path: &str) -> io::Result<usize> {
        let mut id = ROOT;
        for name in path
            .trim_matches('/')
            .split('/')
            .filter(|name| !name.is_empty())
        {
            id = self.child(id, name)?.ok_or(ErrorKind::NotFound)?;
        }
        Ok(id)
    }

    pub fn path(&self, mut id: usize) -> io::Result<String> {
        let mut names = Vec::new();
        while id != ROOT {
            let node = self.node(id)?;
            names.push(node.name.as_str());
            id = node.parent;
        }
        names.reverse();
        Ok(names.join("/"))
    }

    #[cfg(windows)]
    pub fn destination<'a>(&self, path: &'a str) -> io::Result<(usize, &'a str)> {
        let (parent, name) = path.rsplit_once('/').ok_or(ErrorKind::InvalidInput)?;
        if name.is_empty() {
            return Err(ErrorKind::InvalidInput.into());
        }
        Ok((self.lookup(parent)?, name))
    }

    pub fn attributes(&self, id: usize) -> io::Result<Attributes> {
        let node = self.node(id)?;
        Ok(Attributes {
            size: match &node.kind {
                Kind::Directory(_) => None,
                Kind::File(file) => Some(file.size),
            },
            modified: node.modified,
            linked: node.linked,
            mode: node.mode,
        })
    }

    pub fn set_modified(&mut self, id: usize, time: SystemTime) -> io::Result<()> {
        self.node_mut(id)?.modified = time;
        Ok(())
    }

    #[cfg(not(windows))]
    pub fn set_mode(&mut self, id: usize, mode: u32) -> io::Result<()> {
        self.node_mut(id)?.mode = (mode & 0o777) as u16;
        Ok(())
    }

    pub fn scratch_path(&self) -> &Path {
        self.transaction.scratch_path()
    }

    pub fn children(&self, id: usize) -> io::Result<Vec<(usize, &str)>> {
        let parent = self.node(id)?.parent;
        let mut listed = vec![(id, "."), (parent, "..")];
        for &child in self.directory(id)?.values() {
            listed.push((child, self.node(child)?.name.as_str()));
        }
        Ok(listed)
    }

    fn insert(
        &mut self,
        parent: usize,
        name: &str,
        file: Option<Data>,
        modified: SystemTime,
    ) -> io::Result<usize> {
        let key = self.key(name)?;
        if self.directory(parent)?.contains_key(&key) {
            return Err(ErrorKind::AlreadyExists.into());
        }
        let id = self.nodes.len();
        self.nodes.push(Some(Node {
            parent,
            name: name.to_owned(),
            linked: true,
            opens: 0,
            modified,
            mode: if file.is_some() { 0o600 } else { 0o700 },
            kind: file.map_or_else(
                || Kind::Directory(BTreeMap::new()),
                |data| Kind::File(Box::new(data)),
            ),
        }));
        self.directory_mut(parent).insert(key, id);
        Ok(id)
    }

    fn new_path(&self, parent: usize, name: &str) -> io::Result<String> {
        if !self.node(parent)?.linked {
            return Err(ErrorKind::NotFound.into());
        }
        let parent = self.path(parent)?;
        let path = if parent.is_empty() {
            name.to_owned()
        } else {
            format!("{parent}/{name}")
        };
        mounted_path(&path).map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
        Ok(path)
    }

    pub fn create(&mut self, parent: usize, name: &str, directory: bool) -> io::Result<usize> {
        self.new_path(parent, name)?;
        let id = self.insert(
            parent,
            name,
            (!directory).then(|| Data::new(None, 0)),
            SystemTime::now(),
        )?;
        self.dirty = true;
        Ok(id)
    }

    pub fn open_file(&mut self, id: usize, write: bool, truncate: bool) -> io::Result<OpenFile> {
        if self.attributes(id)?.size.is_none() {
            return Err(ErrorKind::IsADirectory.into());
        }
        if truncate {
            self.resize(id, 0)?;
        }
        self.node_mut(id)?.opens += 1;
        let writable = write || truncate;
        self.writers += usize::from(writable);
        Ok(OpenFile(((id as u64 + 1) << 1) | u64::from(writable)))
    }

    pub fn flush_on_close(&mut self, handle: OpenFile) -> io::Result<()> {
        if handle.writable() && self.writers == 1 {
            self.flush()?;
        }
        Ok(())
    }

    pub fn close_file(&mut self, handle: OpenFile) -> io::Result<()> {
        let id = handle.id();
        self.node_mut(id)?.opens -= 1;
        self.reclaim(id);
        if handle.writable() {
            self.writers -= 1;
            // Two flush callbacks may both see more than one open file. The final release
            // still publishes the batch after both handles have been dropped.
            if self.writers == 0 {
                self.flush()?;
            }
        }
        Ok(())
    }

    fn reclaim(&mut self, id: usize) {
        if self
            .node(id)
            .is_ok_and(|node| !node.linked && node.opens == 0)
        {
            self.nodes[id] = None;
        }
    }

    pub fn read(&self, id: usize, offset: u64, bytes: &mut [u8]) -> io::Result<usize> {
        let Kind::File(file) = &self.node(id)?.kind else {
            return Err(ErrorKind::IsADirectory.into());
        };
        file.read(offset, bytes)
    }

    pub fn write(&mut self, id: usize, offset: u64, bytes: &[u8]) -> io::Result<usize> {
        let node = self
            .nodes
            .get_mut(id)
            .and_then(Option::as_mut)
            .ok_or(ErrorKind::NotFound)?;
        let Kind::File(file) = &mut node.kind else {
            return Err(ErrorKind::IsADirectory.into());
        };
        let count = file.write(self.transaction.scratch_path(), offset, bytes)?;
        if count != 0 {
            self.dirty |= node.linked;
            node.modified = SystemTime::now();
        }
        Ok(count)
    }

    pub fn resize(&mut self, id: usize, size: u64) -> io::Result<()> {
        if size > MOUNT_FILE_LIMIT {
            return Err(ErrorKind::FileTooLarge.into());
        }
        let node = self.node_mut(id)?;
        let Kind::File(file) = &mut node.kind else {
            return Err(ErrorKind::IsADirectory.into());
        };
        if size != file.size {
            file.resize(size);
            node.modified = SystemTime::now();
            self.dirty |= node.linked;
        }
        Ok(())
    }

    pub fn remove(
        &mut self,
        parent: usize,
        name: &str,
        directory: bool,
    ) -> Result<(), RemovalError> {
        let key = self.key(name)?;
        let id = *self
            .directory(parent)?
            .get(&key)
            .ok_or_else(|| io::Error::from(ErrorKind::NotFound))?;
        self.check_remove(id, directory)?;
        let was_dirty = self.dirty;
        self.directory_mut(parent).remove(&key);
        self.node_mut(id)?.linked = false;
        self.dirty = true;
        let revision = self.transaction.revision();
        let result = self.flush();
        let published = self.transaction.revision() != revision;
        if result.is_err() && !published {
            self.directory_mut(parent).insert(key, id);
            self.node_mut(id)?.linked = true;
            self.dirty = was_dirty;
        } else {
            self.reclaim(id);
        }
        result.map_err(|error| RemovalError::Publication {
            error,
            #[cfg(windows)]
            published,
        })
    }

    fn check_remove(&self, id: usize, directory: bool) -> io::Result<()> {
        match (&self.node(id)?.kind, directory) {
            (Kind::Directory(children), true) if !children.is_empty() => {
                Err(ErrorKind::DirectoryNotEmpty.into())
            }
            (Kind::Directory(_), false) => Err(ErrorKind::IsADirectory.into()),
            (Kind::File(_), true) => Err(ErrorKind::NotADirectory.into()),
            _ => Ok(()),
        }
    }

    fn validate_destination(&self, id: usize, path: &str) -> io::Result<()> {
        mounted_path(path).map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
        if let Kind::Directory(children) = &self.node(id)?.kind {
            for &child in children.values() {
                self.validate_destination(child, &format!("{path}/{}", self.node(child)?.name))?;
            }
        }
        Ok(())
    }

    pub fn rename(
        &mut self,
        parent: usize,
        name: &str,
        new_parent: usize,
        new_name: &str,
        no_replace: bool,
    ) -> io::Result<()> {
        let key = self.key(name)?;
        let new_key = self.key(new_name)?;
        let id = *self
            .directory(parent)?
            .get(&key)
            .ok_or(ErrorKind::NotFound)?;
        let replaced = self
            .directory(new_parent)?
            .get(&new_key)
            .copied()
            .filter(|&other| other != id);
        if let Some(other) = replaced {
            if no_replace {
                return Err(ErrorKind::AlreadyExists.into());
            }
            self.check_remove(other, self.attributes(id)?.size.is_none())?;
        }
        let mut ancestor = new_parent;
        loop {
            if ancestor == id {
                return Err(ErrorKind::InvalidInput.into());
            }
            if ancestor == ROOT {
                break;
            }
            ancestor = self.node(ancestor)?.parent;
        }
        self.validate_destination(id, &self.new_path(new_parent, new_name)?)?;
        let previous_name = self.node(id)?.name.clone();
        if parent == new_parent && previous_name == new_name {
            return Ok(());
        }

        let was_dirty = self.dirty;
        self.directory_mut(parent).remove(&key);
        self.directory_mut(new_parent).insert(new_key.clone(), id);
        if let Some(other) = replaced {
            self.node_mut(other)?.linked = false;
        }
        let node = self.node_mut(id)?;
        node.name = new_name.to_owned();
        node.parent = new_parent;
        self.dirty = true;
        let revision = self.transaction.revision();
        let result = self.flush();
        if result.is_err() && self.transaction.revision() == revision {
            self.directory_mut(new_parent).remove(&new_key);
            self.directory_mut(parent).insert(key, id);
            let node = self.node_mut(id)?;
            node.name = previous_name;
            node.parent = parent;
            if let Some(other) = replaced {
                self.directory_mut(new_parent).insert(new_key, other);
                self.node_mut(other)?.linked = true;
            }
            self.dirty = was_dirty;
        } else if let Some(other) = replaced {
            self.reclaim(other);
        }
        result
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.sync_publication()?;
        if !self.dirty {
            return Ok(());
        }
        let mut entries = Vec::new();
        Self::collect_nodes(&self.nodes, ROOT, "", &mut entries)?;
        entries.sort_by(|left, right| left.0.split('/').cmp(right.0.split('/')));
        let folder = self.folder || !matches!(entries.as_slice(), [(_, _, Some(_))]);
        let ids: Vec<_> = entries.iter().map(|&(_, id, _)| id).collect();
        let mut changed: Vec<_> = entries
            .iter()
            .map(|(_, _, file)| {
                file.filter(|file| file.changed())
                    .map(|file| Content { file })
            })
            .collect();
        let reader = self.transaction.commit(
            entries
                .into_iter()
                .zip(&mut changed)
                .map(|((path, _, file), changed)| {
                    let entry = match (file, changed) {
                        (Some(file), Some(read)) => MountedEntry::Changed {
                            read,
                            size: file.size,
                            original: file.original.as_ref().map(|(entry, _)| *entry),
                        },
                        (Some(file), None) => {
                            MountedEntry::Original(file.original.as_ref().unwrap().0)
                        }
                        (None, _) => MountedEntry::Directory,
                    };
                    (path, entry)
                }),
            folder,
        )?;
        let reader = Arc::new(Mutex::new(reader));
        for (entry, id) in ids.into_iter().enumerate() {
            let node = self.nodes[id].as_mut().expect("published node");
            if let Kind::File(file) = &mut node.kind {
                // Detached handles retain their previous snapshot and scratch extents.
                **file = Data::new(Some((entry, reader.clone())), file.size);
            }
        }
        self.folder = folder;
        self.dirty = false;
        self.needs_sync = true;
        self.sync_publication()
    }

    fn sync_publication(&mut self) -> io::Result<()> {
        if self.needs_sync {
            self.transaction.sync_publication()?;
            self.needs_sync = false;
        }
        Ok(())
    }

    fn collect_nodes<'a>(
        nodes: &'a [Option<Node>],
        id: usize,
        path: &str,
        entries: &mut Vec<(String, usize, Option<&'a Data>)>,
    ) -> io::Result<()> {
        let node = nodes[id].as_ref().ok_or(ErrorKind::NotFound)?;
        match &node.kind {
            Kind::Directory(children) => {
                if id != ROOT {
                    entries.push((path.to_owned(), id, None));
                }
                for &child in children.values() {
                    let name = &nodes[child].as_ref().ok_or(ErrorKind::NotFound)?.name;
                    let child_path = if path.is_empty() {
                        name.to_owned()
                    } else {
                        format!("{path}/{name}")
                    };
                    Self::collect_nodes(nodes, child, &child_path, entries)?;
                }
            }
            Kind::File(file) => entries.push((path.to_owned(), id, Some(file))),
        }
        Ok(())
    }
}

struct Content<'a> {
    file: &'a Data,
}

impl MountedContent for Content<'_> {
    fn read_at(&mut self, offset: u64, bytes: &mut [u8]) -> io::Result<usize> {
        self.file.read(offset, bytes)
    }

    fn unchanged(&self, offset: u64, length: usize) -> bool {
        let end = offset + length as u64;
        end <= self.file.base_limit
            && self.file.overlay.as_ref().is_none_or(|overlay| {
                overlay
                    .blocks
                    .range(offset / BLOCK..=(end - 1) / BLOCK)
                    .next()
                    .is_none()
            })
    }
}

struct Data {
    original: Option<(usize, Reader)>,
    original_size: u64,
    base_limit: u64,
    size: u64,
    overlay: Option<Overlay>,
}

impl Data {
    fn new(original: Option<(usize, Reader)>, size: u64) -> Self {
        Self {
            original,
            original_size: size,
            base_limit: size,
            size,
            overlay: None,
        }
    }

    fn changed(&self) -> bool {
        self.original.is_none()
            || self.size != self.original_size
            || self.base_limit != self.original_size
            || self
                .overlay
                .as_ref()
                .is_some_and(|overlay| !overlay.blocks.is_empty())
    }

    fn resize(&mut self, size: u64) {
        self.base_limit = self.base_limit.min(size);
        if let Some(overlay) = &mut self.overlay {
            overlay.resize(size);
        }
        self.size = size;
    }

    fn read(&self, offset: u64, bytes: &mut [u8]) -> io::Result<usize> {
        let length = (bytes.len() as u64).min(self.size.saturating_sub(offset)) as usize;
        let mut done = 0;
        while done < length {
            let start = offset + done as u64;
            let within = start % BLOCK;
            let count = (BLOCK - within).min((length - done) as u64) as usize;
            let output = &mut bytes[done..done + count];
            if let Some((overlay, block)) = self.overlay.as_ref().and_then(|overlay| {
                overlay
                    .blocks
                    .get(&(start / BLOCK))
                    .map(|block| (overlay, block))
            }) {
                let available = block.1.saturating_sub(within).min(count as u64) as usize;
                let mut file = &overlay.file;
                file.seek(SeekFrom::Start(block.0 + within))?;
                file.read_exact(&mut output[..available])?;
                output[available..].fill(0);
            } else {
                let limit = self.base_limit.saturating_sub(start).min(count as u64) as usize;
                if let Some((entry, reader)) = self.original.as_ref().filter(|_| limit != 0) {
                    let read = reader
                        .lock()
                        .map_err(|_| io::Error::other("archive reader failed"))?
                        .read(*entry, start, &mut output[..limit])?;
                    if read != limit {
                        return Err(ErrorKind::UnexpectedEof.into());
                    }
                }
                output[limit..].fill(0);
            }
            done += count;
        }
        Ok(length)
    }

    fn write(&mut self, directory: &Path, offset: u64, bytes: &[u8]) -> io::Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        offset
            .checked_add(bytes.len() as u64)
            .filter(|&end| end <= MOUNT_FILE_LIMIT)
            .ok_or(ErrorKind::FileTooLarge)?;
        if self.overlay.is_none() {
            self.overlay = Some(Overlay {
                file: tempfile::tempfile_in(directory)?,
                blocks: BTreeMap::new(),
                free: Vec::new(),
                end: 0,
            });
        }
        let mut block = vec![0; BLOCK as usize];
        let mut written = 0;
        while written < bytes.len() {
            let start = offset + written as u64;
            let within = (start % BLOCK) as usize;
            let count = (block.len() - within).min(bytes.len() - written);
            let result = (|| {
                if count != block.len() {
                    let read = self.read(start - within as u64, &mut block)?;
                    block[read..].fill(0);
                }
                block[within..within + count].copy_from_slice(&bytes[written..written + count]);
                self.overlay.as_mut().unwrap().put(start / BLOCK, &block)
            })();
            if let Err(error) = result {
                return if written == 0 {
                    Err(error)
                } else {
                    Ok(written)
                };
            }
            written += count;
            self.size = self.size.max(offset + written as u64);
        }
        Ok(written)
    }
}

struct Overlay {
    file: File,
    /// Logical block to (byte offset in the scratch file, valid prefix length).
    blocks: BTreeMap<u64, (u64, u64)>,
    free: Vec<u64>,
    end: u64,
}

impl Overlay {
    fn resize(&mut self, size: u64) {
        self.free.extend(
            self.blocks
                .split_off(&size.div_ceil(BLOCK))
                .into_values()
                .map(|(slot, _)| slot),
        );
        if !size.is_multiple_of(BLOCK)
            && let Some((_, valid)) = self.blocks.get_mut(&(size / BLOCK))
        {
            *valid = (*valid).min(size % BLOCK);
        }
    }

    fn put(&mut self, index: u64, data: &[u8]) -> io::Result<()> {
        let slot = match self.free.pop() {
            Some(slot) => slot,
            None => {
                let slot = self.end;
                self.end = self.end.checked_add(BLOCK).ok_or(ErrorKind::FileTooLarge)?;
                slot
            }
        };
        let result = self
            .file
            .seek(SeekFrom::Start(slot))
            .and_then(|_| self.file.write_all(data));
        if let Err(error) = result {
            self.free.push(slot);
            return Err(error);
        }
        if let Some((previous, _)) = self.blocks.insert(index, (slot, BLOCK)) {
            self.free.push(previous);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;
    use crate::archive::{
        Archive, Container, GroupState, PackOptions, Protection, pack_path_with_options,
    };

    fn sample(work: &Path) -> io::Result<PathBuf> {
        let input = work.join("source");
        fs::create_dir(&input)?;
        fs::write(input.join("original.txt"), b"0123456789")?;
        let path = work.join("data.holo");
        pack_path_with_options(
            &input,
            &path,
            PackOptions {
                container: Container::V07(Protection::Normal),
                ..PackOptions::default()
            },
        )?;
        Ok(path)
    }

    #[test]
    fn sparse_writes_and_replacement_rename_keep_open_handles_valid() -> io::Result<()> {
        let work = tempfile::tempdir()?;
        let archive = sample(work.path())?;
        let mut volume = Writable::open(&archive, None, false)?;
        assert!(Writable::open(&archive, None, false).is_err());
        let old = volume.child(ROOT, "original.txt")?.unwrap();
        let old_handle = volume.open_file(old, true, false)?;
        assert_eq!(volume.write(old, 3, b"HOLO")?, 4);
        let far = 5 * (1_u64 << 30);
        assert_eq!(volume.write(old, far, b"end")?, 3);
        let mut bytes = [0; 5];
        assert_eq!(volume.read(old, far - 2, &mut bytes)?, 5);
        assert_eq!(&bytes, b"\0\0end");
        volume.resize(old, 9)?;
        volume.resize(old, 12)?;
        assert_eq!(volume.read(old, 7, &mut bytes)?, 5);
        assert_eq!(&bytes, b"78\0\0\0");
        volume.flush()?;

        let dir = volume.create(ROOT, "editing", true)?;
        let temp = volume.create(dir, "tmp", false)?;
        let temp_handle = volume.open_file(temp, true, false)?;
        assert_eq!(volume.write(temp, 0, b"saved")?, 5);
        assert_eq!(
            volume
                .rename(dir, "tmp", ROOT, "original.txt", true)
                .unwrap_err()
                .kind(),
            ErrorKind::AlreadyExists
        );
        volume.rename(dir, "tmp", ROOT, "original.txt", false)?;
        assert_eq!(volume.child(dir, "tmp")?, None);
        assert_eq!(volume.child(ROOT, "original.txt")?, Some(temp));
        assert_eq!(volume.read(old, 3, &mut bytes)?, 5);
        assert_eq!(&bytes, b"HOLO7");
        assert_eq!(volume.read(temp, 0, &mut bytes)?, 5);
        assert_eq!(&bytes, b"saved");
        volume.close_file(old_handle)?;
        assert!(volume.attributes(old).is_err());
        volume.close_file(temp_handle)?;
        drop(volume);

        let mut stored = Archive::open(File::open(archive)?)?;
        assert_eq!(stored.verify()?.state(), GroupState::Intact);
        assert_eq!(stored.read_range("original.txt", 0, &mut bytes)?, 5);
        assert_eq!(&bytes, b"saved");
        assert!(
            stored
                .entries()
                .any(|entry| entry.path == "editing" && entry.size.is_none())
        );
        Ok(())
    }

    #[test]
    fn failed_publication_rolls_back_the_rename_in_the_mounted_namespace() -> io::Result<()> {
        let work = tempfile::tempdir()?;
        let archive = sample(work.path())?;
        let mut volume = Writable::open(&archive, None, false)?;
        let old = volume.child(ROOT, "original.txt")?.unwrap();
        let temp = volume.create(ROOT, "tmp", false)?;
        volume.write(temp, 0, b"pending")?;

        let previous = work.path().join("previous.holo");
        fs::rename(&archive, &previous)?;
        fs::write(&archive, b"changed outside HOLO")?;
        assert!(
            volume
                .rename(ROOT, "tmp", ROOT, "original.txt", false)
                .is_err()
        );
        assert_eq!(volume.child(ROOT, "original.txt")?, Some(old));
        assert_eq!(volume.child(ROOT, "tmp")?, Some(temp));
        assert_eq!(fs::read(&archive)?, b"changed outside HOLO");
        Ok(())
    }

    #[test]
    fn overlapping_writers_publish_a_single_batch_and_rebase_open_files() -> io::Result<()> {
        let work = tempfile::tempdir()?;
        let archive = sample(work.path())?;
        let previous = fs::read(&archive)?;
        let mut volume = Writable::open(&archive, None, false)?;
        let first = volume.child(ROOT, "original.txt")?.unwrap();
        let second = volume.create(ROOT, "second.txt", false)?;
        let writer = volume.open_file(first, true, false)?;
        let other = volume.open_file(second, true, false)?;
        let read_only = volume.open_file(second, false, false)?;
        volume.write(first, 0, b"ONE")?;
        volume.write(second, 0, b"TWO")?;
        let mut bytes = [0; 3];
        assert_eq!(volume.read(read_only.id(), 0, &mut bytes)?, 3);
        assert_eq!(&bytes, b"TWO");

        volume.flush_on_close(read_only)?;
        volume.close_file(read_only)?;
        // Both close callbacks can arrive before either handle is released.
        volume.flush_on_close(writer)?;
        volume.flush_on_close(other)?;
        volume.close_file(writer)?;
        assert_eq!(fs::read(&archive)?, previous);
        volume.close_file(other)?;
        assert_eq!(volume.transaction.revision(), 1);

        let mut published = Archive::open(File::open(&archive)?)?;
        assert_eq!(published.read_range("original.txt", 0, &mut bytes)?, 3);
        assert_eq!(&bytes, b"ONE");
        assert_eq!(published.read_range("second.txt", 0, &mut bytes)?, 3);
        assert_eq!(&bytes, b"TWO");
        let Kind::File(data) = &volume.node(second)?.kind else {
            panic!("expected a rebased file");
        };
        assert!(!data.changed());
        assert!(data.overlay.is_none());

        let writer = volume.open_file(first, true, false)?;
        let other = volume.open_file(second, true, false)?;
        volume.write(first, 0, b"NEW")?;
        volume.write(second, 0, b"YES")?;
        volume.flush()?;
        volume.close_file(writer)?;
        volume.close_file(other)?;
        assert_eq!(volume.transaction.revision(), 2);
        let mut published = Archive::open(File::open(archive)?)?;
        assert_eq!(published.read_range("original.txt", 0, &mut bytes)?, 3);
        assert_eq!(&bytes, b"NEW");
        assert_eq!(published.read_range("second.txt", 0, &mut bytes)?, 3);
        assert_eq!(&bytes, b"YES");
        Ok(())
    }
}
