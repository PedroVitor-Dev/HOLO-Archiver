use std::os::windows::ffi::OsStrExt;
use std::time::Duration;

use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

use super::*;
use crate::mount::writable::{Attributes, OpenFile, RemovalError};

const O_TRUNC: c_int = 0x0200;
const ENOSPC: c_int = 28;
const EPERM: c_int = 1;

pub(super) fn install(ops: &mut Operations) {
    ops.getattr = Some(getattr);
    ops.fgetattr = Some(fgetattr);
    ops.getpath = Some(getpath);
    ops.open = Some(open);
    ops.create = Some(create);
    ops.read = Some(read);
    ops.write = Some(write);
    ops.truncate = Some(truncate);
    ops.ftruncate = Some(ftruncate);
    ops.flush = Some(flush);
    ops.fsync = Some(fsync);
    ops.release = Some(release);
    ops.opendir = Some(opendir);
    ops.readdir = Some(readdir);
    ops.fsyncdir = Some(fsync);
    ops.mkdir = Some(mkdir);
    ops.unlink = Some(unlink);
    ops.rmdir = Some(rmdir);
    ops.rename = Some(rename);
    ops.statfs = Some(statfs);
    ops.access = Some(access);
    ops.utime = None;
    ops.utimens = Some(utimens);
}

fn errno(error: io::Error) -> c_int {
    match error.kind() {
        ErrorKind::NotFound => ENOENT,
        ErrorKind::AlreadyExists => 17,
        ErrorKind::InvalidInput => EINVAL,
        ErrorKind::NotADirectory => ENOTDIR,
        ErrorKind::IsADirectory => EISDIR,
        ErrorKind::DirectoryNotEmpty => 41,
        ErrorKind::PermissionDenied => 13,
        ErrorKind::ReadOnlyFilesystem => EROFS,
        ErrorKind::StorageFull => ENOSPC,
        ErrorKind::FileTooLarge => 27,
        _ => {
            report(&error.to_string());
            EIO
        }
    }
}

fn edit(callback: impl FnOnce(&mut Writable) -> io::Result<c_int>) -> c_int {
    guard(|| {
        let mut state = volume().writable.lock().map_err(|_| EIO)?;
        callback(state.as_mut().ok_or(EROFS)?).map_err(errno)
    })
}

unsafe fn standard_path<'a>(path: CPath) -> io::Result<&'a str> {
    if path.is_null() {
        return Err(ErrorKind::NotFound.into());
    }
    // SAFETY: each callback receives a WinFsp path that stays valid until it returns.
    unsafe { CStr::from_ptr(path) }
        .to_str()
        .map_err(|_| ErrorKind::InvalidInput.into())
}

unsafe fn id(volume: &Writable, path: CPath, info: *const FileInfo) -> io::Result<usize> {
    // SAFETY: WinFsp passes its initialized file info when the callback has one.
    if let Some(handle) = unsafe { info.as_ref() }.and_then(|info| OpenFile::from_raw(info.fh)) {
        return Ok(handle.id());
    }
    volume.lookup(unsafe { standard_path(path)? })
}

fn stat(id: usize, attributes: Attributes) -> Stat {
    let timestamps = attributes
        .modified
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let time = Timespec {
        tv_sec: timestamps.as_secs() as i64,
        tv_nsec: timestamps.subsec_nanos().into(),
    };
    let (size, mode) = match attributes.size {
        Some(size) => (size, S_IFREG),
        None => (0, S_IFDIR),
    };
    Stat {
        st_mode: mode | u32::from(attributes.mode),
        st_nlink: u16::from(attributes.linked),
        st_ino: id as u64 + 1,
        st_size: size as i64,
        st_blksize: BLOCK as i32,
        st_blocks: size.div_ceil(512) as i64,
        st_atim: time,
        st_mtim: time,
        st_ctim: time,
        st_birthtim: time,
        ..Stat::default()
    }
}

unsafe extern "C" fn getattr(path: CPath, out: *mut Stat) -> c_int {
    unsafe { fgetattr(path, out, ptr::null_mut()) }
}

unsafe extern "C" fn fgetattr(path: CPath, out: *mut Stat, info: *mut FileInfo) -> c_int {
    edit(|volume| {
        let id = unsafe { id(volume, path, info)? };
        unsafe { out.write(stat(id, volume.attributes(id)?)) };
        Ok(0)
    })
}

unsafe extern "C" fn getpath(
    path: CPath,
    buffer: *mut c_char,
    size: usize,
    info: *mut FileInfo,
) -> c_int {
    guard(|| {
        let state = volume().writable.lock().map_err(|_| EIO)?;
        let edited = state.as_ref().ok_or(EROFS)?;
        let id = unsafe { id(edited, path, info) }.map_err(errno)?;
        let stored = edited.path(id).map_err(errno)?;
        if stored.len() + 2 > size {
            return Err(ENAMETOOLONG);
        }
        unsafe {
            *buffer = b'/' as c_char;
            ptr::copy_nonoverlapping(stored.as_ptr(), buffer.add(1).cast::<u8>(), stored.len());
            *buffer.add(stored.len() + 1) = 0;
        }
        Ok(0)
    })
}

unsafe extern "C" fn open(path: CPath, info: *mut FileInfo) -> c_int {
    edit(|volume| {
        let id = volume.lookup(unsafe { standard_path(path)? })?;
        let info = unsafe { &mut *info };
        info.fh = volume
            .open_file(id, info.flags & O_ACCMODE != 0, info.flags & O_TRUNC != 0)?
            .raw();
        Ok(0)
    })
}

unsafe extern "C" fn create(path: CPath, _mode: u32, info: *mut FileInfo) -> c_int {
    edit(|volume| {
        let (parent, name) = volume.destination(unsafe { standard_path(path)? })?;
        let id = volume.create(parent, name, false)?;
        let handle = volume.open_file(id, true, false)?;
        unsafe { (*info).fh = handle.raw() };
        Ok(0)
    })
}

unsafe extern "C" fn read(
    path: CPath,
    buffer: *mut c_char,
    size: usize,
    offset: i64,
    info: *mut FileInfo,
) -> c_int {
    if size == 0 {
        return 0;
    }
    edit(|volume| {
        let id = unsafe { id(volume, path, info)? };
        let offset = u64::try_from(offset).map_err(|_| ErrorKind::InvalidInput)?;
        let output = unsafe {
            std::slice::from_raw_parts_mut(buffer.cast::<u8>(), size.min(i32::MAX as usize))
        };
        Ok(volume.read(id, offset, output)? as c_int)
    })
}

unsafe extern "C" fn write(
    path: CPath,
    buffer: *const c_char,
    size: usize,
    offset: i64,
    info: *mut FileInfo,
) -> c_int {
    if size == 0 {
        return 0;
    }
    edit(|volume| {
        let id = unsafe { id(volume, path, info)? };
        let offset = u64::try_from(offset).map_err(|_| ErrorKind::InvalidInput)?;
        let bytes =
            unsafe { std::slice::from_raw_parts(buffer.cast::<u8>(), size.min(i32::MAX as usize)) };
        Ok(volume.write(id, offset, bytes)? as c_int)
    })
}

unsafe extern "C" fn truncate(path: CPath, length: i64) -> c_int {
    unsafe { ftruncate(path, length, ptr::null_mut()) }
}

unsafe extern "C" fn ftruncate(path: CPath, length: i64, info: *mut FileInfo) -> c_int {
    edit(|volume| {
        let id = unsafe { id(volume, path, info)? };
        volume.resize(
            id,
            u64::try_from(length).map_err(|_| ErrorKind::InvalidInput)?,
        )?;
        Ok(0)
    })
}

fn save(operation: impl FnOnce(&mut Writable) -> io::Result<()>) -> c_int {
    edit(|volume| {
        if let Err(error) = operation(volume) {
            report(&format!("save failed: {error}"));
            return Err(error);
        }
        Ok(0)
    })
}

unsafe extern "C" fn flush(_path: CPath, info: *mut FileInfo) -> c_int {
    let Some(handle) = unsafe { info.as_ref() }.and_then(|info| OpenFile::from_raw(info.fh)) else {
        return 0;
    };
    save(|volume| volume.flush_on_close(handle))
}

unsafe extern "C" fn fsync(_path: CPath, _datasync: c_int, _info: *mut FileInfo) -> c_int {
    save(|edited| {
        edited.flush()?;
        volume().check_deletions()
    })
}

unsafe extern "C" fn release(_path: CPath, info: *mut FileInfo) -> c_int {
    let Some(handle) = unsafe { info.as_ref() }.and_then(|info| OpenFile::from_raw(info.fh)) else {
        return -EINVAL;
    };
    save(|volume| volume.close_file(handle))
}

unsafe extern "C" fn opendir(path: CPath, _info: *mut FileInfo) -> c_int {
    edit(|volume| {
        let id = volume.lookup(unsafe { standard_path(path)? })?;
        if volume.attributes(id)?.size.is_some() {
            return Err(ErrorKind::NotADirectory.into());
        }
        Ok(0)
    })
}

unsafe extern "C" fn readdir(
    path: CPath,
    buffer: *mut c_void,
    filler: Option<FillDir>,
    _offset: i64,
    _info: *mut FileInfo,
) -> c_int {
    edit(|volume| {
        let filler = filler.ok_or(ErrorKind::InvalidInput)?;
        let id = volume.lookup(unsafe { standard_path(path)? })?;
        for (child, name) in volume.children(id)? {
            let name = CString::new(name)?;
            let stat = stat(child, volume.attributes(child)?);
            if unsafe { filler(buffer, name.as_ptr(), &stat, 0) } != 0 {
                break;
            }
        }
        Ok(0)
    })
}

unsafe extern "C" fn mkdir(path: CPath, _mode: u32) -> c_int {
    edit(|volume| {
        let (parent, name) = volume.destination(unsafe { standard_path(path)? })?;
        volume.create(parent, name, true)?;
        Ok(0)
    })
}

fn remove(path: CPath, directory: bool) -> c_int {
    save(|edited| {
        let path = unsafe { standard_path(path)? };
        let (parent, name) = edited.destination(path)?;
        let id = edited.child(parent, name)?.ok_or(ErrorKind::NotFound)?;
        let stored_path = edited.path(id)?;
        let result = edited.remove(parent, name, directory);
        // WinFsp's FUSE cleanup can discard unlink's error. Preserve unpublished
        // failures so an explicit sync or a graceful unmount still reports them.
        let mut failures = volume()
            .failed_deletions
            .lock()
            .map_err(|_| io::Error::other("mount state failed"))?;
        match result {
            Ok(()) => {
                failures.remove(&stored_path);
                Ok(())
            }
            Err(RemovalError::Publication { error, published }) => {
                if published {
                    failures.remove(&stored_path);
                    return Err(error);
                }
                let message = io::Error::new(error.kind(), error.to_string());
                failures.insert(stored_path, message);
                Err(error)
            }
            Err(RemovalError::Request(error)) => Err(error),
        }
    })
}

unsafe extern "C" fn unlink(path: CPath) -> c_int {
    remove(path, false)
}

unsafe extern "C" fn rmdir(path: CPath) -> c_int {
    remove(path, true)
}

unsafe extern "C" fn rename(old: CPath, new: CPath) -> c_int {
    edit(|volume| {
        let (parent, name) = volume.destination(unsafe { standard_path(old)? })?;
        let (new_parent, new_name) = volume.destination(unsafe { standard_path(new)? })?;
        volume.rename(parent, name, new_parent, new_name, false)?;
        Ok(0)
    })
}

unsafe extern "C" fn access(path: CPath, _mask: c_int) -> c_int {
    edit(|volume| {
        volume.lookup(unsafe { standard_path(path)? })?;
        Ok(0)
    })
}

unsafe extern "C" fn utimens(path: CPath, times: *const c_void) -> c_int {
    if times.is_null() {
        return -EPERM;
    }
    edit(|volume| {
        let id = volume.lookup(unsafe { standard_path(path)? })?;
        let time = unsafe { *times.cast::<Timespec>().add(1) };
        let nanos = u32::try_from(time.tv_nsec)
            .ok()
            .filter(|&nanos| nanos < 1_000_000_000)
            .ok_or(ErrorKind::InvalidInput)?;
        let stamp = if time.tv_sec < 0 {
            UNIX_EPOCH
                .checked_sub(Duration::from_secs(time.tv_sec.unsigned_abs()))
                .and_then(|stamp| stamp.checked_add(Duration::from_nanos(nanos.into())))
        } else {
            UNIX_EPOCH.checked_add(Duration::new(time.tv_sec as u64, nanos))
        }
        .ok_or(ErrorKind::InvalidInput)?;
        volume.set_modified(id, stamp)?;
        Ok(0)
    })
}

unsafe extern "C" fn statfs(_path: CPath, out: *mut Statvfs) -> c_int {
    edit(|volume| {
        let path: Vec<u16> = volume
            .scratch_path()
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        let (mut available, mut size, mut free) = (0, 0, 0);
        if unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut available, &mut size, &mut free) } == 0
        {
            return Err(io::Error::last_os_error());
        }
        unsafe {
            out.write(Statvfs {
                f_bsize: BLOCK,
                f_frsize: BLOCK,
                f_blocks: size / BLOCK,
                f_bfree: free / BLOCK,
                f_bavail: available / BLOCK,
                f_files: 1 << 18,
                f_ffree: 1 << 18,
                f_favail: 1 << 18,
                f_fsid: 0,
                f_flag: 0,
                f_namemax: 255,
            })
        };
        Ok(0)
    })
}
