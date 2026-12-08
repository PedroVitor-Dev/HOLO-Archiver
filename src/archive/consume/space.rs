//! Free space, volumes and sparse files, the platform facts a consuming extraction plans with.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;

/// Bytes available to this user on the volume that holds `path`, when the system reports them.
pub fn free_bytes(path: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut available = 0u64;
        // SAFETY: `wide` is NUL-terminated and the output pointer is valid.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut available,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(available)
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        let text = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
        // SAFETY: an all-zero statvfs is a valid output buffer.
        let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: `text` is NUL-terminated and `stats` is writable.
        let ok = unsafe { libc::statvfs(text.as_ptr(), &mut stats) } == 0;
        ok.then(|| stats.f_bavail as u64 * stats.f_frsize as u64)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = path;
        None
    }
}

/// Whether two existing paths live on the same volume, so freeing one gives space to the other.
pub fn same_volume(first: &Path, second: &Path) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(fs::metadata(first)?.dev() == fs::metadata(second)?.dev())
    }
    #[cfg(windows)]
    {
        Ok(volume_root(first)?.eq_ignore_ascii_case(&volume_root(second)?))
    }
}

#[cfg(windows)]
fn volume_root(path: &Path) -> io::Result<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetVolumePathNameW;
    let full = fs::canonicalize(path)?;
    let wide: Vec<u16> = full.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut buffer = vec![0u16; 32_768];
    // SAFETY: both buffers are valid and the length matches the output buffer.
    if unsafe { GetVolumePathNameW(wide.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let length = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    Ok(String::from_utf16_lossy(&buffer[..length]))
}

/// Mark a new, empty file sparse where the system needs it, so writing far into it does not
/// allocate the gap. Unix file systems with holes do this on their own.
pub fn make_sparse(file: &File) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::IO::DeviceIoControl;
        use windows_sys::Win32::System::Ioctl::FSCTL_SET_SPARSE;
        let mut returned = 0u32;
        // SAFETY: the handle is open and no input or output buffer is passed.
        let ok = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_SET_SPARSE,
                std::ptr::null(),
                0,
                std::ptr::null_mut(),
                0,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    #[cfg(not(windows))]
    let _ = file;
    Ok(())
}

/// Cut a file to `length` and give the space back now. On Windows, setting the end of file alone
/// keeps the clusters until the handle closes, so the allocation is shrunk as well.
pub fn shrink(file: &File, length: u64) -> io::Result<()> {
    file.set_len(length)?;
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ALLOCATION_INFO, FileAllocationInfo, SetFileInformationByHandle,
        };
        let info = FILE_ALLOCATION_INFO {
            AllocationSize: i64::try_from(length).map_err(io::Error::other)?,
        };
        // SAFETY: the handle is open for writing and `info` matches the class and size passed.
        let ok = unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileAllocationInfo,
                (&info as *const FILE_ALLOCATION_INFO).cast(),
                size_of::<FILE_ALLOCATION_INFO>() as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    file.sync_all()
}

/// Bytes a file takes on the volume, which is less than its length when it has holes.
fn allocated(path: &Path, file: &File) -> io::Result<u64> {
    #[cfg(windows)]
    {
        let _ = file;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{GetCompressedFileSizeW, INVALID_FILE_SIZE};
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut high = 0u32;
        // SAFETY: `wide` is NUL-terminated and `high` is writable.
        let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
        if low == INVALID_FILE_SIZE {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(0) {
                return Err(error);
            }
        }
        Ok((u64::from(high) << 32) | u64::from(low))
    }
    #[cfg(unix)]
    {
        let _ = path;
        use std::os::unix::fs::MetadataExt;
        Ok(file.metadata()?.blocks() * 512)
    }
}

/// Whether files in `directory` can hold holes: a write 64 MiB into a new file must not take
/// 64 MiB. FAT32 and exFAT cannot, NTFS, ReFS, APFS, ext4, XFS and btrfs can.
pub fn supports_holes(directory: &Path) -> io::Result<bool> {
    const FAR: u64 = 64 << 20;
    let probe = tempfile::Builder::new()
        .prefix(".holo-sparse-")
        .tempfile_in(directory)?;
    let path = probe.path().to_path_buf();
    let mut file = OpenOptions::new().write(true).open(&path)?;
    if make_sparse(&file).is_err() {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(FAR))?;
    file.write_all(&[1])?;
    file.sync_all()?;
    let used = allocated(&path, &file)?;
    drop(file);
    Ok(used < FAR / 4)
}
