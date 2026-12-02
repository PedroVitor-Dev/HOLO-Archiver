use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use fuser::{
    Config, Errno, FileAttr, FileHandle, FileType, Filesystem, FopenFlags, Generation, INodeNo,
    LockOwner, MountOption, OpenAccMode, OpenFlags, ReplyAttr, ReplyData, ReplyDirectory,
    ReplyEntry, ReplyOpen, ReplyStatfs, Request, Session,
};

use super::writable::Writable;
use super::{Kind, Tree};
use crate::archive::{Archive, RandomReader};

mod editable;

const TTL: Duration = Duration::from_secs(1);
const BLOCK_SIZE: u32 = 4096;

struct Volume {
    tree: Tree,
    reader: Mutex<RandomReader<File>>,
    modified: SystemTime,
    uid: u32,
    gid: u32,
}

fn inode(id: usize) -> INodeNo {
    INodeNo(id as u64 + 1)
}

fn node_id(ino: INodeNo, tree: &Tree) -> Result<usize, Errno> {
    let id = ino.0.checked_sub(1).and_then(|id| usize::try_from(id).ok());
    id.filter(|&id| id < tree.len()).ok_or(Errno::ENOENT)
}

impl Volume {
    fn attr(&self, id: usize) -> FileAttr {
        let (kind, size, perm, nlink) = match &self.tree.node(id).kind {
            Kind::Directory { children } => {
                let subdirs = children
                    .iter()
                    .filter(|&&child| matches!(self.tree.node(child).kind, Kind::Directory { .. }))
                    .count();
                (FileType::Directory, 0, 0o555, 2 + subdirs as u32)
            }
            Kind::File { size, .. } => (FileType::RegularFile, *size, 0o444, 1),
        };
        FileAttr {
            ino: inode(id),
            size,
            blocks: size.div_ceil(512),
            atime: self.modified,
            mtime: self.modified,
            ctime: self.modified,
            crtime: self.modified,
            kind,
            perm,
            nlink,
            uid: self.uid,
            gid: self.gid,
            rdev: 0,
            blksize: BLOCK_SIZE,
            flags: 0,
        }
    }
}

impl Filesystem for Volume {
    fn lookup(&self, _req: &Request, parent: INodeNo, name: &OsStr, reply: ReplyEntry) {
        let id = node_id(parent, &self.tree).and_then(|parent| {
            if !matches!(self.tree.node(parent).kind, Kind::Directory { .. }) {
                return Err(Errno::ENOTDIR);
            }
            match name.to_str() {
                Some(".") => Ok(parent),
                Some("..") => Ok(self.tree.parent(parent)),
                Some(name) => self.tree.exact_child(parent, name).ok_or(Errno::ENOENT),
                None => Err(Errno::ENOENT),
            }
        });
        match id {
            Ok(id) => reply.entry(&TTL, &self.attr(id), Generation(0)),
            Err(error) => reply.error(error),
        }
    }

    fn getattr(&self, _req: &Request, ino: INodeNo, _fh: Option<FileHandle>, reply: ReplyAttr) {
        match node_id(ino, &self.tree) {
            Ok(id) => reply.attr(&TTL, &self.attr(id)),
            Err(error) => reply.error(error),
        }
    }

    fn open(
        &self,
        _req: &Request,
        ino: INodeNo,
        flags: OpenFlags,
        _kill_suid_gid: bool,
        reply: ReplyOpen,
    ) {
        match node_id(ino, &self.tree) {
            Err(error) => reply.error(error),
            Ok(_) if flags.acc_mode() != OpenAccMode::O_RDONLY || flags.0 & libc::O_TRUNC != 0 => {
                reply.error(Errno::EROFS);
            }
            Ok(id) if matches!(self.tree.node(id).kind, Kind::Directory { .. }) => {
                reply.error(Errno::EISDIR);
            }
            Ok(_) => reply.opened(FileHandle(0), FopenFlags::empty()),
        }
    }

    fn read(
        &self,
        _req: &Request,
        ino: INodeNo,
        _fh: FileHandle,
        offset: u64,
        size: u32,
        _flags: OpenFlags,
        _lock_owner: Option<LockOwner>,
        reply: ReplyData,
    ) {
        let id = match node_id(ino, &self.tree) {
            Ok(id) => id,
            Err(error) => return reply.error(error),
        };
        let Kind::File {
            entry,
            size: file_size,
        } = self.tree.node(id).kind
        else {
            return reply.error(Errno::EISDIR);
        };
        let count = file_size.saturating_sub(offset).min(u64::from(size)) as usize;
        let mut bytes = Vec::new();
        if bytes.try_reserve_exact(count).is_err() {
            return reply.error(Errno::ENOMEM);
        }
        bytes.resize(count, 0);
        let Ok(mut reader) = self.reader.lock() else {
            return reply.error(Errno::EIO);
        };
        match reader.read(entry, offset, &mut bytes) {
            Ok(read) if read == count => reply.data(&bytes),
            _ => reply.error(Errno::EIO),
        }
    }

    fn readdir(
        &self,
        _req: &Request,
        ino: INodeNo,
        _fh: FileHandle,
        offset: u64,
        mut reply: ReplyDirectory,
    ) {
        let id = match node_id(ino, &self.tree) {
            Ok(id) => id,
            Err(error) => return reply.error(error),
        };
        let Kind::Directory { children } = &self.tree.node(id).kind else {
            return reply.error(Errno::ENOTDIR);
        };
        let entries = [(id, "."), (self.tree.parent(id), "..")].into_iter().chain(
            children
                .iter()
                .map(|&child| (child, self.tree.node(child).name.as_str())),
        );
        for (position, (child, name)) in entries.enumerate().skip(offset as usize) {
            let kind = match self.tree.node(child).kind {
                Kind::Directory { .. } => FileType::Directory,
                Kind::File { .. } => FileType::RegularFile,
            };
            if reply.add(inode(child), position as u64 + 1, kind, name) {
                break;
            }
        }
        reply.ok();
    }

    fn statfs(&self, _req: &Request, _ino: INodeNo, reply: ReplyStatfs) {
        reply.statfs(
            self.tree.total().div_ceil(u64::from(BLOCK_SIZE)),
            0,
            0,
            self.tree.len() as u64,
            0,
            BLOCK_SIZE,
            255,
            BLOCK_SIZE,
        );
    }
}

pub(super) fn mount(
    archive: &Path,
    mountpoint: &str,
    dictionaries: Option<&Path>,
    writable: bool,
) -> io::Result<()> {
    if mountpoint.contains(['\n', '\r', '\t']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid mountpoint characters",
        ));
    }
    let mountpoint = Path::new(mountpoint).canonicalize()?;
    if !mountpoint.is_dir() || fs::read_dir(&mountpoint)?.next().transpose()?.is_some() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the mountpoint must be an empty directory",
        ));
    }
    let mut config = Config::default();
    config.mount_options = vec![
        MountOption::FSName("holo".into()),
        if writable {
            MountOption::RW
        } else {
            MountOption::RO
        },
        MountOption::DefaultPermissions,
        MountOption::NoSuid,
        MountOption::NoDev,
    ];
    #[cfg(target_os = "linux")]
    config
        .mount_options
        .push(MountOption::Subtype("holo".into()));
    // SAFETY: these libc functions only return the effective credentials of this process.
    let (uid, gid) = unsafe { (libc::geteuid(), libc::getegid()) };
    if writable {
        let state = Arc::new(Mutex::new(Writable::open(archive, dictionaries, false)?));
        let volume = editable::Volume {
            state: state.clone(),
            uid,
            gid,
        };
        let result = serve(volume, &mountpoint, &config);
        state
            .lock()
            .map_err(|_| io::Error::other("mount state failed"))?
            .flush()?;
        return result;
    }
    let source = File::open(archive)?;
    let metadata = source.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the archive must be a regular file",
        ));
    }
    let reader = RandomReader::new(Archive::open_with_dictionary_dir(source, dictionaries)?);
    let tree = Tree::new(
        reader
            .entries()
            .enumerate()
            .map(|(index, entry)| (index, entry.path, entry.size)),
    );
    let volume = Volume {
        tree,
        reader: Mutex::new(reader),
        modified: metadata.modified().unwrap_or(UNIX_EPOCH),
        uid,
        gid,
    };
    serve(volume, &mountpoint, &config)
}

fn serve(volume: impl Filesystem, mountpoint: &Path, config: &Config) -> io::Result<()> {
    let (stop, stopped) = mpsc::channel();
    let on_signal = stop.clone();
    ctrlc::set_handler(move || {
        let _ = on_signal.send(());
    })
    .map_err(io::Error::other)?;

    let mut session = Session::new(volume, mountpoint, config)?;
    let mut unmounter = session.unmount_callable();
    thread::spawn(move || {
        while stopped.recv().is_ok() {
            match unmounter.unmount() {
                Ok(()) => break,
                Err(error) => eprintln!("holo: unmount failed: {error}"),
            }
        }
    });
    if !io::stdin().is_terminal() {
        thread::spawn(move || {
            let mut line = String::new();
            let _ = io::stdin().read_line(&mut line);
            let _ = stop.send(());
        });
    }
    writeln!(io::stdout().lock(), "mounted\t{}", mountpoint.display())?;
    session.run()
}
