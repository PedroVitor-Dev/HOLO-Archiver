use std::ffi::CString;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;

use fuser::{
    BsdFileFlags, Owner, RenameFlags, ReplyCreate, ReplyEmpty, ReplyWrite, TimeOrNow, WriteFlags,
};

use super::*;
use crate::mount::writable::{Attributes, OpenFile};

const WRITABLE_TTL: Duration = Duration::ZERO;

pub(super) struct Volume {
    pub state: Arc<Mutex<Writable>>,
    pub uid: u32,
    pub gid: u32,
}

fn id(ino: INodeNo) -> Result<usize, Errno> {
    ino.0
        .checked_sub(1)
        .and_then(|id| usize::try_from(id).ok())
        .ok_or(Errno::ENOENT)
}

fn name(value: &OsStr) -> Result<&str, Errno> {
    value.to_str().ok_or(Errno::EINVAL)
}

fn errno(error: io::Error) -> Errno {
    match error.kind() {
        ErrorKind::NotFound => Errno::ENOENT,
        ErrorKind::AlreadyExists => Errno::EEXIST,
        ErrorKind::InvalidInput => Errno::EINVAL,
        ErrorKind::NotADirectory => Errno::ENOTDIR,
        ErrorKind::IsADirectory => Errno::EISDIR,
        ErrorKind::DirectoryNotEmpty => Errno::ENOTEMPTY,
        ErrorKind::PermissionDenied => Errno::EACCES,
        ErrorKind::ReadOnlyFilesystem => Errno::EROFS,
        ErrorKind::StorageFull => Errno::ENOSPC,
        ErrorKind::FileTooLarge => Errno::EFBIG,
        _ => Errno::EIO,
    }
}

fn reply_empty(reply: ReplyEmpty, result: Result<(), Errno>) {
    match result {
        Ok(()) => reply.ok(),
        Err(error) => reply.error(error),
    }
}

impl Volume {
    fn edit<T>(
        &self,
        operation: impl FnOnce(&mut Writable) -> Result<T, Errno>,
    ) -> Result<T, Errno> {
        let mut state = self.state.lock().map_err(|_| Errno::EIO)?;
        operation(&mut state)
    }

    fn attr(&self, node: usize, attr: Attributes) -> FileAttr {
        let (kind, size) = match attr.size {
            Some(size) => (FileType::RegularFile, size),
            None => (FileType::Directory, 0),
        };
        FileAttr {
            ino: inode(node),
            size,
            blocks: size.div_ceil(512),
            atime: attr.modified,
            mtime: attr.modified,
            ctime: attr.modified,
            crtime: attr.modified,
            kind,
            perm: attr.mode,
            nlink: u32::from(attr.linked) * if attr.size.is_none() { 2 } else { 1 },
            uid: self.uid,
            gid: self.gid,
            rdev: 0,
            blksize: BLOCK_SIZE,
            flags: 0,
        }
    }

    fn save(&self, reply: ReplyEmpty, operation: impl FnOnce(&mut Writable) -> io::Result<()>) {
        let result = self.edit(|state| {
            operation(state).map_err(|error| {
                eprintln!("holo: save failed: {error}");
                errno(error)
            })
        });
        reply_empty(reply, result);
    }

    fn remove(&self, parent: INodeNo, child: &OsStr, directory: bool, reply: ReplyEmpty) {
        let result = self.edit(|state| {
            state
                .remove(id(parent)?, name(child)?, directory)
                .map_err(|error| errno(error.into()))
        });
        reply_empty(reply, result);
    }

    fn make(
        &self,
        parent: INodeNo,
        child: &OsStr,
        permissions: u32,
        directory: bool,
    ) -> Result<(FileAttr, FileHandle), Errno> {
        self.edit(|state| {
            let id = state
                .create(id(parent)?, name(child)?, directory)
                .map_err(errno)?;
            state.set_mode(id, permissions).map_err(errno)?;
            let handle = if directory {
                0
            } else {
                state.open_file(id, true, false).map_err(errno)?.raw()
            };
            Ok((
                self.attr(id, state.attributes(id).map_err(errno)?),
                FileHandle(handle),
            ))
        })
    }
}

impl Filesystem for Volume {
    fn lookup(&self, _req: &Request, parent: INodeNo, child: &OsStr, reply: ReplyEntry) {
        let result = self.edit(|state| {
            let node = state
                .child(id(parent)?, name(child)?)
                .map_err(errno)?
                .ok_or(Errno::ENOENT)?;
            Ok(self.attr(node, state.attributes(node).map_err(errno)?))
        });
        match result {
            Ok(attr) => reply.entry(&WRITABLE_TTL, &attr, Generation(0)),
            Err(error) => reply.error(error),
        }
    }

    fn getattr(&self, _req: &Request, ino: INodeNo, _fh: Option<FileHandle>, reply: ReplyAttr) {
        let result = self.edit(|state| {
            let id = id(ino)?;
            Ok(self.attr(id, state.attributes(id).map_err(errno)?))
        });
        match result {
            Ok(attr) => reply.attr(&WRITABLE_TTL, &attr),
            Err(error) => reply.error(error),
        }
    }

    fn setattr(
        &self,
        _req: &Request,
        ino: INodeNo,
        mode: Option<u32>,
        uid: Option<u32>,
        gid: Option<u32>,
        size: Option<u64>,
        _atime: Option<TimeOrNow>,
        mtime: Option<TimeOrNow>,
        _ctime: Option<SystemTime>,
        _fh: Option<FileHandle>,
        _crtime: Option<SystemTime>,
        _chgtime: Option<SystemTime>,
        _bkuptime: Option<SystemTime>,
        flags: Option<BsdFileFlags>,
        _kill_suid_gid: bool,
        reply: ReplyAttr,
    ) {
        let result = self.edit(|state| {
            let node = id(ino)?;
            if uid.is_some_and(|uid| uid != self.uid)
                || gid.is_some_and(|gid| gid != self.gid)
                || flags.is_some_and(|flags| !flags.is_empty())
            {
                return Err(Errno::EPERM);
            }
            if let Some(size) = size {
                state.resize(node, size).map_err(errno)?;
            }
            if let Some(mode) = mode {
                state.set_mode(node, mode).map_err(errno)?;
            }
            if let Some(time) = mtime {
                let time = match time {
                    TimeOrNow::SpecificTime(time) => time,
                    TimeOrNow::Now => SystemTime::now(),
                };
                state.set_modified(node, time).map_err(errno)?;
            }
            Ok(self.attr(node, state.attributes(node).map_err(errno)?))
        });
        match result {
            Ok(attr) => reply.attr(&WRITABLE_TTL, &attr),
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
        let result = self.edit(|state| {
            state
                .open_file(
                    id(ino)?,
                    flags.acc_mode() != OpenAccMode::O_RDONLY,
                    flags.0 & libc::O_TRUNC != 0,
                )
                .map_err(errno)
        });
        match result {
            Ok(handle) => reply.opened(FileHandle(handle.raw()), FopenFlags::empty()),
            Err(error) => reply.error(error),
        }
    }

    fn create(
        &self,
        _req: &Request,
        parent: INodeNo,
        child: &OsStr,
        mode: u32,
        umask: u32,
        _flags: i32,
        _kill_suid_gid: bool,
        _owner: Owner,
        reply: ReplyCreate,
    ) {
        match self.make(parent, child, mode & !umask, false) {
            Ok((attr, handle)) => reply.created(
                &WRITABLE_TTL,
                &attr,
                Generation(0),
                handle,
                FopenFlags::empty(),
            ),
            Err(error) => reply.error(error),
        }
    }

    fn mkdir(
        &self,
        _req: &Request,
        parent: INodeNo,
        child: &OsStr,
        mode: u32,
        umask: u32,
        _owner: Owner,
        reply: ReplyEntry,
    ) {
        match self.make(parent, child, mode & !umask, true) {
            Ok((attr, _)) => reply.entry(&WRITABLE_TTL, &attr, Generation(0)),
            Err(error) => reply.error(error),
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
        _owner: Option<LockOwner>,
        reply: ReplyData,
    ) {
        let result = self.edit(|state| {
            let mut bytes = Vec::new();
            bytes
                .try_reserve_exact(size as usize)
                .map_err(|_| Errno::ENOMEM)?;
            bytes.resize(size as usize, 0);
            let count = state.read(id(ino)?, offset, &mut bytes).map_err(errno)?;
            bytes.truncate(count);
            Ok(bytes)
        });
        match result {
            Ok(bytes) => reply.data(&bytes),
            Err(error) => reply.error(error),
        }
    }

    fn write(
        &self,
        _req: &Request,
        ino: INodeNo,
        _fh: FileHandle,
        offset: u64,
        data: &[u8],
        _write_flags: WriteFlags,
        flags: OpenFlags,
        _owner: Option<LockOwner>,
        reply: ReplyWrite,
    ) {
        let result = self.edit(|state| {
            let node = id(ino)?;
            let offset = if flags.0 & libc::O_APPEND != 0 {
                state
                    .attributes(node)
                    .map_err(errno)?
                    .size
                    .ok_or(Errno::EISDIR)?
            } else {
                offset
            };
            state.write(node, offset, data).map_err(errno)
        });
        match result {
            Ok(count) => reply.written(count as u32),
            Err(error) => reply.error(error),
        }
    }

    fn flush(
        &self,
        _req: &Request,
        _ino: INodeNo,
        fh: FileHandle,
        _owner: LockOwner,
        reply: ReplyEmpty,
    ) {
        if let Some(handle) = OpenFile::from_raw(fh.0) {
            self.save(reply, |state| state.flush_on_close(handle));
        } else {
            reply.error(Errno::EBADF);
        }
    }

    fn fsync(
        &self,
        _req: &Request,
        _ino: INodeNo,
        _fh: FileHandle,
        _datasync: bool,
        reply: ReplyEmpty,
    ) {
        self.save(reply, Writable::flush);
    }

    fn fsyncdir(
        &self,
        _req: &Request,
        _ino: INodeNo,
        _fh: FileHandle,
        _datasync: bool,
        reply: ReplyEmpty,
    ) {
        self.save(reply, Writable::flush);
    }

    fn release(
        &self,
        _req: &Request,
        _ino: INodeNo,
        fh: FileHandle,
        _flags: OpenFlags,
        _owner: Option<LockOwner>,
        _flush: bool,
        reply: ReplyEmpty,
    ) {
        if let Some(handle) = OpenFile::from_raw(fh.0) {
            self.save(reply, |state| state.close_file(handle));
        } else {
            reply.error(Errno::EBADF);
        }
    }

    fn rename(
        &self,
        _req: &Request,
        parent: INodeNo,
        old: &OsStr,
        new_parent: INodeNo,
        new: &OsStr,
        flags: RenameFlags,
        _owner: Option<Owner>,
        reply: ReplyEmpty,
    ) {
        let result = self.edit(|state| {
            #[cfg(target_os = "linux")]
            let exclusive = flags == RenameFlags::RENAME_NOREPLACE;
            #[cfg(target_os = "macos")]
            let exclusive = flags == RenameFlags::RENAME_EXCL;
            if !flags.is_empty() && !exclusive {
                return Err(Errno::EINVAL);
            }
            state
                .rename(
                    id(parent)?,
                    name(old)?,
                    id(new_parent)?,
                    name(new)?,
                    exclusive,
                )
                .map_err(errno)
        });
        reply_empty(reply, result);
    }

    fn unlink(&self, _req: &Request, parent: INodeNo, child: &OsStr, reply: ReplyEmpty) {
        self.remove(parent, child, false, reply);
    }

    fn rmdir(&self, _req: &Request, parent: INodeNo, child: &OsStr, reply: ReplyEmpty) {
        self.remove(parent, child, true, reply);
    }

    fn readdir(
        &self,
        _req: &Request,
        ino: INodeNo,
        _fh: FileHandle,
        offset: u64,
        mut reply: ReplyDirectory,
    ) {
        let result = self.edit(|state| {
            for (position, (node, name)) in state
                .children(id(ino)?)
                .map_err(errno)?
                .into_iter()
                .enumerate()
                .skip(offset as usize)
            {
                let kind = self.attr(node, state.attributes(node).map_err(errno)?).kind;
                if reply.add(inode(node), position as u64 + 1, kind, name) {
                    break;
                }
            }
            Ok(())
        });
        match result {
            Ok(()) => reply.ok(),
            Err(error) => reply.error(error),
        }
    }

    fn statfs(&self, _req: &Request, _ino: INodeNo, reply: ReplyStatfs) {
        let result = self.edit(|state| {
            let path = CString::new(state.scratch_path().as_os_str().as_bytes())
                .map_err(|_| Errno::EINVAL)?;
            let mut stats = std::mem::MaybeUninit::<libc::statvfs>::uninit();
            // SAFETY: path is NUL-terminated and stats points to writable storage.
            if unsafe { libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 {
                return Err(errno(io::Error::last_os_error()));
            }
            Ok(unsafe { stats.assume_init() })
        });
        match result {
            Ok(stats) => reply.statfs(
                stats.f_blocks as _,
                stats.f_bfree as _,
                stats.f_bavail as _,
                stats.f_files as _,
                stats.f_ffree as _,
                stats.f_bsize as _,
                255,
                stats.f_frsize as _,
            ),
            Err(error) => reply.error(error),
        }
    }
}
