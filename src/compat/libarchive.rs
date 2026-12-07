// Keep the external decoder's ABI and lifetime in one place. The rest of compat
// only sees checked headers and a byte stream.
use std::ffi::{CStr, c_char, c_int, c_void};
use std::io::{self, Read};
use std::path::Path;
use std::ptr::NonNull;

type Archive = *mut c_void;
type Entry = *mut c_void;
#[cfg(any(windows, target_os = "macos"))]
type Mode = u16;
#[cfg(not(any(windows, target_os = "macos")))]
type Mode = u32;

macro_rules! decoder_api {
    ($($name:ident: $ty:ty),+ $(,)?) => {
        struct Api {
            $($name: $ty,)+
            _library: Library,
        }

        impl Api {
            fn load() -> io::Result<Self> {
                let library = Library::open()?;
                Ok(Self {
                    $($name: {
                        let address = library.symbol(concat!(stringify!($name), "\0").as_bytes())?;
                        // The symbol names and types below are from libarchive's public C headers.
                        unsafe { std::mem::transmute::<*mut c_void, $ty>(address) }
                    },)+
                    _library: library,
                })
            }
        }
    };
}

decoder_api! {
    archive_version_number: unsafe extern "C" fn() -> c_int,
    archive_read_new: unsafe extern "C" fn() -> Archive,
    archive_read_free: unsafe extern "C" fn(Archive) -> c_int,
    archive_read_support_filter_all: unsafe extern "C" fn(Archive) -> c_int,
    archive_read_support_format_all: unsafe extern "C" fn(Archive) -> c_int,
    archive_read_support_format_raw: unsafe extern "C" fn(Archive) -> c_int,
    archive_read_add_passphrase: unsafe extern "C" fn(Archive, *const c_char) -> c_int,
    archive_read_next_header: unsafe extern "C" fn(Archive, *mut Entry) -> c_int,
    archive_read_data: unsafe extern "C" fn(Archive, *mut c_void, usize) -> isize,
    archive_format: unsafe extern "C" fn(Archive) -> c_int,
    archive_format_name: unsafe extern "C" fn(Archive) -> *const c_char,
    archive_filter_code: unsafe extern "C" fn(Archive, c_int) -> c_int,
    archive_filter_bytes: unsafe extern "C" fn(Archive, c_int) -> i64,
    archive_error_string: unsafe extern "C" fn(Archive) -> *const c_char,
    archive_entry_pathname_utf8: unsafe extern "C" fn(Entry) -> *const c_char,
    archive_entry_filetype: unsafe extern "C" fn(Entry) -> Mode,
    archive_entry_hardlink: unsafe extern "C" fn(Entry) -> *const c_char,
    archive_entry_symlink: unsafe extern "C" fn(Entry) -> *const c_char,
    archive_entry_size_is_set: unsafe extern "C" fn(Entry) -> c_int,
    archive_entry_size: unsafe extern "C" fn(Entry) -> i64,
    archive_entry_mtime_is_set: unsafe extern "C" fn(Entry) -> c_int,
    archive_entry_mtime: unsafe extern "C" fn(Entry) -> i64,
    archive_entry_mtime_nsec: unsafe extern "C" fn(Entry) -> std::ffi::c_long,
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };

    pub(super) struct Library(windows_sys::Win32::Foundation::HMODULE);

    impl Library {
        pub(super) fn open() -> io::Result<Self> {
            let name: Vec<_> = "archiveint.dll".encode_utf16().chain([0]).collect();
            let handle = unsafe {
                LoadLibraryExW(
                    name.as_ptr(),
                    std::ptr::null_mut(),
                    LOAD_LIBRARY_SEARCH_SYSTEM32,
                )
            };
            if handle.is_null() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "Windows libarchive (archiveint.dll) is unavailable",
                ));
            }
            Ok(Self(handle))
        }

        pub(super) fn symbol(&self, name: &[u8]) -> io::Result<*mut c_void> {
            unsafe { GetProcAddress(self.0, name.as_ptr()) }
                .map(|symbol| symbol as *mut c_void)
                .ok_or_else(|| super::missing_symbol(name))
        }

        pub(super) fn open_file(&self, archive: Archive, path: &Path) -> io::Result<c_int> {
            type Open = unsafe extern "C" fn(Archive, *const u16, usize) -> c_int;
            let address = self.symbol(b"archive_read_open_filename_w\0")?;
            let open: Open = unsafe { std::mem::transmute(address) };
            let path = path
                .as_os_str()
                .encode_wide()
                .chain([0])
                .collect::<Vec<_>>();
            Ok(unsafe { open(archive, path.as_ptr(), 64 * 1024) })
        }
    }

    impl Drop for Library {
        fn drop(&mut self) {
            unsafe { windows_sys::Win32::Foundation::FreeLibrary(self.0) };
        }
    }
}

#[cfg(unix)]
mod platform {
    use super::*;
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    #[cfg_attr(target_os = "linux", link(name = "dl"))]
    unsafe extern "C" {
        fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
    }

    pub(super) struct Library(NonNull<c_void>);

    impl Library {
        pub(super) fn open() -> io::Result<Self> {
            let names: &[&CStr] = if cfg!(target_os = "macos") {
                &[c"/usr/lib/libarchive.2.dylib", c"libarchive.dylib"]
            } else {
                &[c"libarchive.so.13", c"libarchive.so"]
            };
            names
                .iter()
                .find_map(|name| NonNull::new(unsafe { dlopen(name.as_ptr(), 2) }))
                .map(Self)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "libarchive is unavailable"))
        }

        pub(super) fn symbol(&self, name: &[u8]) -> io::Result<*mut c_void> {
            NonNull::new(unsafe { dlsym(self.0.as_ptr(), name.as_ptr().cast()) })
                .map(NonNull::as_ptr)
                .ok_or_else(|| super::missing_symbol(name))
        }

        pub(super) fn open_file(&self, archive: Archive, path: &Path) -> io::Result<c_int> {
            type Open = unsafe extern "C" fn(Archive, *const c_char, usize) -> c_int;
            let address = self.symbol(b"archive_read_open_filename\0")?;
            let open: Open = unsafe { std::mem::transmute(address) };
            let path = CString::new(path.as_os_str().as_bytes())?;
            Ok(unsafe { open(archive, path.as_ptr(), 64 * 1024) })
        }
    }

    impl Drop for Library {
        fn drop(&mut self) {
            unsafe { dlclose(self.0.as_ptr()) };
        }
    }
}

use platform::Library;

fn missing_symbol(name: &[u8]) -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        format!(
            "libarchive lacks {}",
            String::from_utf8_lossy(&name[..name.len() - 1])
        ),
    )
}

pub(super) struct Reader {
    archive: NonNull<c_void>,
    api: Api,
}

pub(super) struct Header {
    pub path: String,
    pub directory: bool,
    pub regular: bool,
    pub size: Option<u64>,
    pub modified: Option<(i64, u32)>,
}

impl Reader {
    pub fn open(path: &Path, password: Option<&CStr>) -> io::Result<Self> {
        let api = Api::load()?;
        let version = unsafe { (api.archive_version_number)() };
        if !(3_000_000..3_999_000).contains(&version) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "libarchive 3.x is required",
            ));
        }
        let archive = unsafe { (api.archive_read_new)() };
        let archive = NonNull::new(archive)
            .ok_or_else(|| io::Error::other("libarchive allocation failed"))?;
        let reader = Self { archive, api };
        let handle = reader.archive.as_ptr();
        unsafe {
            // Some system builds report WARN when an optional filter is unavailable.
            let filters = (reader.api.archive_read_support_filter_all)(handle);
            if filters < -20 {
                reader.checked(filters)?;
            }
            reader.checked((reader.api.archive_read_support_format_all)(handle))?;
            reader.checked((reader.api.archive_read_support_format_raw)(handle))?;
            if let Some(password) = password {
                reader.checked((reader.api.archive_read_add_passphrase)(
                    handle,
                    password.as_ptr(),
                ))?;
            }
        }
        reader.checked(reader.api._library.open_file(handle, path)?)?;
        Ok(reader)
    }

    pub fn next(&mut self) -> io::Result<Option<Header>> {
        let handle = self.archive.as_ptr();
        let mut entry = std::ptr::null_mut();
        let status = unsafe { (self.api.archive_read_next_header)(handle, &mut entry) };
        if status == 1 {
            return Ok(None);
        }
        self.checked(status)?;
        if entry.is_null() {
            return Err(io::Error::other("libarchive returned an empty entry"));
        }
        unsafe {
            let name = (self.api.archive_entry_pathname_utf8)(entry);
            if name.is_null() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "entry has no UTF-8 pathname",
                ));
            }
            let path = CStr::from_ptr(name)
                .to_str()
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?
                .to_owned();
            let kind = (self.api.archive_entry_filetype)(entry);
            let link = !(self.api.archive_entry_hardlink)(entry).is_null()
                || !(self.api.archive_entry_symlink)(entry).is_null();
            let size = ((self.api.archive_entry_size_is_set)(entry) != 0)
                .then(|| u64::try_from((self.api.archive_entry_size)(entry)))
                .transpose()
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid entry size"))?;
            let modified = ((self.api.archive_entry_mtime_is_set)(entry) != 0).then(|| {
                (
                    (self.api.archive_entry_mtime)(entry),
                    (self.api.archive_entry_mtime_nsec)(entry) as u32,
                )
            });
            Ok(Some(Header {
                path,
                directory: kind == 0o040000 && !link,
                regular: kind == 0o100000 && !link,
                size,
                modified,
            }))
        }
    }

    pub fn format(&self) -> io::Result<(String, bool)> {
        let handle = self.archive.as_ptr();
        unsafe {
            let raw = (self.api.archive_format)(handle) == 0x90000;
            if raw && (self.api.archive_filter_code)(handle, 0) <= 0 {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "unrecognized archive format",
                ));
            }
            let name = (self.api.archive_format_name)(handle);
            let name = if name.is_null() {
                "external".to_owned()
            } else {
                CStr::from_ptr(name).to_string_lossy().into_owned()
            };
            Ok((name, raw))
        }
    }

    /// Archive bytes the decoder has read so far, as the progress of a whole-archive pass.
    pub fn report(&self) {
        if holo_archiver::progress::enabled() {
            // Filter -1 is the last one, which reads the archive file itself.
            let read = unsafe { (self.api.archive_filter_bytes)(self.archive.as_ptr(), -1) };
            holo_archiver::progress::reach(u64::try_from(read).unwrap_or(0));
        }
    }

    fn checked(&self, status: c_int) -> io::Result<()> {
        if status == 0 {
            return Ok(());
        }
        let message = unsafe { (self.api.archive_error_string)(self.archive.as_ptr()) };
        let message = if message.is_null() {
            format!("libarchive status {status}")
        } else {
            unsafe { CStr::from_ptr(message) }
                .to_string_lossy()
                .into_owned()
        };
        Err(io::Error::new(io::ErrorKind::InvalidData, message))
    }
}

impl Read for Reader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = unsafe {
            (self.api.archive_read_data)(
                self.archive.as_ptr(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
            )
        };
        if count < 0 {
            self.checked(count as c_int)?;
        }
        self.report();
        Ok(count as usize)
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        unsafe { (self.api.archive_read_free)(self.archive.as_ptr()) };
    }
}
