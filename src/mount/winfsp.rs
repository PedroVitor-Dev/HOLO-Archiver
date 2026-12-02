//! Native volume through the FUSE layer of WinFsp, loaded when `holo mount` runs.
//!
//! Building HOLO needs no WinFsp files: the DLL comes from the WinFsp installation at run time and
//! the structures below follow `inc/fuse/winfsp_fuse.h`, `fuse_common.h` and `fuse.h` of WinFsp 2.x
//! for 64-bit Windows. Errors use the Microsoft C runtime errno values, as WinFsp expects from a
//! native Windows file system ('W' environment).

use std::collections::BTreeMap;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fs::File;
use std::io::{self, BufRead, ErrorKind, Read, Seek, SeekFrom};
use std::os::windows::fs::FileExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::UNIX_EPOCH;

use super::tree::{Kind, Tree};
use super::writable::Writable;
use crate::archive::{Archive, RandomReader};

mod editable;

const ENOENT: c_int = 2;
const EIO: c_int = 5;
const ENOTDIR: c_int = 20;
const EISDIR: c_int = 21;
const EINVAL: c_int = 22;
const EROFS: c_int = 30;
const ENAMETOOLONG: c_int = 38;

const S_IFDIR: u32 = 0o040000;
const S_IFREG: u32 = 0o100000;
const W_OK: c_int = 2;
const O_ACCMODE: c_int = 3;
const KEEP_CACHE: u32 = 1 << 1;
const BLOCK: u64 = 4096;
/// Readers of the mounted archive at once, each with its own cursor and caches.
const READERS: usize = 4;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

#[repr(C)]
#[derive(Default)]
struct Stat {
    st_dev: u32,
    st_ino: u64,
    st_mode: u32,
    st_nlink: u16,
    st_uid: u32,
    st_gid: u32,
    st_rdev: u32,
    st_size: i64,
    st_atim: Timespec,
    st_mtim: Timespec,
    st_ctim: Timespec,
    st_blksize: i32,
    st_blocks: i64,
    st_birthtim: Timespec,
}

#[repr(C)]
struct Statvfs {
    f_bsize: u64,
    f_frsize: u64,
    f_blocks: u64,
    f_bfree: u64,
    f_bavail: u64,
    f_files: u64,
    f_ffree: u64,
    f_favail: u64,
    f_fsid: u64,
    f_flag: u64,
    f_namemax: u64,
}

#[repr(C)]
struct FileInfo {
    flags: c_int,
    fh_old: u32,
    writepage: c_int,
    /// direct_io, keep_cache, flush and nonseekable bits.
    bits: u32,
    fh: u64,
    lock_owner: u64,
}

#[repr(C)]
struct Context {
    fuse: *mut c_void,
    uid: u32,
    gid: u32,
    pid: i32,
    private_data: *mut c_void,
    umask: u32,
}

#[repr(C)]
struct Env {
    environment: u32,
    memalloc: unsafe extern "C" fn(usize) -> *mut c_void,
    memfree: unsafe extern "C" fn(*mut c_void),
    daemonize: extern "C" fn(c_int) -> c_int,
    set_signal_handlers: extern "C" fn(*mut c_void) -> c_int,
    conv_to_win_path: Option<unsafe extern "C" fn()>,
    winpid_to_pid: Option<unsafe extern "C" fn()>,
    reserved: [Option<unsafe extern "C" fn()>; 2],
}

type CPath = *const c_char;
type Unused = Option<unsafe extern "C" fn()>;
type FillDir = unsafe extern "C" fn(*mut c_void, *const c_char, *const Stat, i64) -> c_int;

/// `struct fuse_operations` up to the WinFsp `getpath`; WinFsp copies only `opsize` bytes.
#[repr(C)]
#[derive(Default)]
struct Operations {
    getattr: Option<unsafe extern "C" fn(CPath, *mut Stat) -> c_int>,
    getdir: Unused,
    readlink: Unused,
    mknod: Option<unsafe extern "C" fn(CPath, u32, u32) -> c_int>,
    mkdir: Option<unsafe extern "C" fn(CPath, u32) -> c_int>,
    unlink: Option<unsafe extern "C" fn(CPath) -> c_int>,
    rmdir: Option<unsafe extern "C" fn(CPath) -> c_int>,
    symlink: Option<unsafe extern "C" fn(CPath, CPath) -> c_int>,
    rename: Option<unsafe extern "C" fn(CPath, CPath) -> c_int>,
    link: Option<unsafe extern "C" fn(CPath, CPath) -> c_int>,
    chmod: Option<unsafe extern "C" fn(CPath, u32) -> c_int>,
    chown: Option<unsafe extern "C" fn(CPath, u32, u32) -> c_int>,
    truncate: Option<unsafe extern "C" fn(CPath, i64) -> c_int>,
    utime: Option<unsafe extern "C" fn(CPath, *mut c_void) -> c_int>,
    open: Option<unsafe extern "C" fn(CPath, *mut FileInfo) -> c_int>,
    read: Option<unsafe extern "C" fn(CPath, *mut c_char, usize, i64, *mut FileInfo) -> c_int>,
    write: Option<unsafe extern "C" fn(CPath, *const c_char, usize, i64, *mut FileInfo) -> c_int>,
    statfs: Option<unsafe extern "C" fn(CPath, *mut Statvfs) -> c_int>,
    flush: Option<unsafe extern "C" fn(CPath, *mut FileInfo) -> c_int>,
    release: Option<unsafe extern "C" fn(CPath, *mut FileInfo) -> c_int>,
    fsync: Option<unsafe extern "C" fn(CPath, c_int, *mut FileInfo) -> c_int>,
    setxattr: Option<unsafe extern "C" fn(CPath, CPath, *const c_char, usize, c_int) -> c_int>,
    getxattr: Unused,
    listxattr: Unused,
    removexattr: Option<unsafe extern "C" fn(CPath, CPath) -> c_int>,
    opendir: Option<unsafe extern "C" fn(CPath, *mut FileInfo) -> c_int>,
    readdir: Option<
        unsafe extern "C" fn(CPath, *mut c_void, Option<FillDir>, i64, *mut FileInfo) -> c_int,
    >,
    releasedir: Option<unsafe extern "C" fn(CPath, *mut FileInfo) -> c_int>,
    fsyncdir: Option<unsafe extern "C" fn(CPath, c_int, *mut FileInfo) -> c_int>,
    init: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    destroy: Unused,
    access: Option<unsafe extern "C" fn(CPath, c_int) -> c_int>,
    create: Option<unsafe extern "C" fn(CPath, u32, *mut FileInfo) -> c_int>,
    ftruncate: Option<unsafe extern "C" fn(CPath, i64, *mut FileInfo) -> c_int>,
    fgetattr: Option<unsafe extern "C" fn(CPath, *mut Stat, *mut FileInfo) -> c_int>,
    lock: Unused,
    utimens: Option<unsafe extern "C" fn(CPath, *const c_void) -> c_int>,
    bmap: Unused,
    /// flag_nullpath_ok, flag_nopath and flag_utime_omit_ok bits.
    flags: u32,
    ioctl: Unused,
    poll: Unused,
    write_buf: Unused,
    read_buf: Unused,
    flock: Unused,
    fallocate: Unused,
    /// WinFsp extension: the stored case of a path opened with another case.
    getpath: Option<unsafe extern "C" fn(CPath, *mut c_char, usize, *mut FileInfo) -> c_int>,
}

type MainReal = unsafe extern "C" fn(
    *mut Env,
    c_int,
    *mut *mut c_char,
    *const Operations,
    usize,
    *mut c_void,
) -> c_int;
type Exit = unsafe extern "C" fn(*mut Env, *mut c_void);
type GetContext = unsafe extern "C" fn(*mut Env) -> *mut Context;

struct Api {
    main_real: MainReal,
    exit: Exit,
    get_context: GetContext,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    fn GetLogicalDrives() -> u32;
    fn SetConsoleCtrlHandler(handler: Option<extern "system" fn(u32) -> i32>, add: i32) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        key: isize,
        subkey: *const u16,
        value: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> i32;
}

unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn free(pointer: *mut c_void);
}

extern "C" fn daemonize(_foreground: c_int) -> c_int {
    0
}

extern "C" fn set_signal_handlers(_session: *mut c_void) -> c_int {
    0
}

/// Message for a machine without WinFsp; the Studio shows its own text before getting here.
pub const MISSING: &str =
    "WinFsp is not installed; install it from https://winfsp.dev/rel/ to mount archives";

struct ReadOnly {
    tree: Tree,
    pool: Pool,
    time: Timespec,
}

struct Volume {
    readonly: Option<ReadOnly>,
    writable: Mutex<Option<Writable>>,
    failed_deletions: Mutex<BTreeMap<String, io::Error>>,
    mountpoint: String,
}

impl Volume {
    fn check_deletions(&self) -> io::Result<()> {
        let failures = self
            .failed_deletions
            .lock()
            .map_err(|_| io::Error::other("mount state failed"))?;
        if let Some((path, error)) = failures.first_key_value() {
            return Err(io::Error::new(
                error.kind(),
                format!("deletion of '{path}' was not published: {error}"),
            ));
        }
        Ok(())
    }
}

static API: OnceLock<Api> = OnceLock::new();
static ENV: AtomicPtr<Env> = AtomicPtr::new(ptr::null_mut());
static VOLUME: OnceLock<Volume> = OnceLock::new();
static FUSE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);
static REPORTED: AtomicUsize = AtomicUsize::new(0);

/// Write a read error to stderr a limited number of times: Windows retries failed reads, and a parent
/// that does not drain stderr must never block the file system.
fn report(message: &str) {
    const LIMIT: usize = 20;
    match REPORTED.fetch_add(1, Ordering::Relaxed) {
        count if count < LIMIT => eprintln!("holo: {message}"),
        LIMIT => eprintln!("holo: further filesystem errors are not shown"),
        _ => {}
    }
}

/// Independent cursors on the file opened when the volume was mounted.
#[derive(Clone)]
struct Snapshot {
    file: Arc<File>,
    length: u64,
    offset: u64,
}

impl Read for Snapshot {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.offset >= self.length {
            return Ok(0);
        }
        let limit = (self.length - self.offset).min(buffer.len() as u64) as usize;
        let count = self.file.seek_read(&mut buffer[..limit], self.offset)?;
        self.offset += count as u64;
        Ok(count)
    }
}

impl Seek for Snapshot {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.offset = match position {
            SeekFrom::Start(offset) => Some(offset),
            SeekFrom::Current(delta) => self.offset.checked_add_signed(delta),
            SeekFrom::End(delta) => self.length.checked_add_signed(delta),
        }
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "invalid archive offset"))?;
        Ok(self.offset)
    }
}

/// Archive readers shared by the WinFsp threads, created on demand up to `READERS`.
struct Pool {
    snapshot: Snapshot,
    dictionaries: Option<PathBuf>,
    state: Mutex<(Vec<RandomReader<Snapshot>>, usize)>,
    returned: Condvar,
}

impl Pool {
    fn take(&self) -> io::Result<RandomReader<Snapshot>> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        loop {
            if let Some(reader) = state.0.pop() {
                return Ok(reader);
            }
            if state.1 < READERS {
                state.1 += 1;
                drop(state);
                let opened = Archive::open_with_dictionary_dir(
                    self.snapshot.clone(),
                    self.dictionaries.as_deref(),
                );
                return match opened {
                    Ok(archive) => Ok(RandomReader::new(archive)),
                    Err(error) => {
                        let mut state = self
                            .state
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner());
                        state.1 -= 1;
                        self.returned.notify_one();
                        Err(error)
                    }
                };
            }
            state = self
                .returned
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    fn give(&self, reader: RandomReader<Snapshot>) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.0.push(reader);
        self.returned.notify_one();
    }

    fn read(&self, entry: usize, offset: u64, output: &mut [u8]) -> io::Result<usize> {
        let mut reader = self.take()?;
        match catch_unwind(AssertUnwindSafe(|| reader.read(entry, offset, output))) {
            Ok(result) => {
                self.give(reader);
                result
            }
            Err(_) => {
                // Drop the reader whose caches may be inconsistent and let another one open.
                let mut state = self
                    .state
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                state.1 -= 1;
                self.returned.notify_one();
                Err(io::Error::other("the archive reader stopped unexpectedly"))
            }
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// The WinFsp installation folder from the registry key its installer writes.
fn install_dir() -> Option<PathBuf> {
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002_u32 as i32 as isize;
    const RRF_RT_REG_SZ: u32 = 0x2;
    let subkey = wide(r"SOFTWARE\WOW6432Node\WinFsp");
    let value = wide("InstallDir");
    let mut buffer = vec![0u16; 1024];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: the strings are NUL-terminated and `size` is the byte length of `buffer`.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let length = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buffer[..length])))
}

fn load() -> io::Result<&'static Api> {
    if let Some(api) = API.get() {
        return Ok(api);
    }
    let missing = || io::Error::new(ErrorKind::NotFound, MISSING);
    let name = if cfg!(target_arch = "aarch64") {
        "winfsp-a64.dll"
    } else {
        "winfsp-x64.dll"
    };
    let dll = install_dir().ok_or_else(missing)?.join("bin").join(name);
    let path = wide(dll.to_str().ok_or_else(missing)?);
    // SAFETY: `path` is a NUL-terminated UTF-16 string.
    let module = unsafe { LoadLibraryW(path.as_ptr()) };
    if module.is_null() {
        return Err(missing());
    }
    let symbol = |name: &CStr| {
        // SAFETY: `module` is a loaded library and `name` is NUL-terminated.
        let address = unsafe { GetProcAddress(module, name.as_ptr()) };
        if address.is_null() {
            Err(io::Error::new(
                ErrorKind::Unsupported,
                "this WinFsp version lacks the FUSE functions HOLO needs; update WinFsp",
            ))
        } else {
            Ok(address)
        }
    };
    // SAFETY: the symbols have these signatures in every WinFsp 2.x release.
    let api = unsafe {
        Api {
            main_real: std::mem::transmute::<*mut c_void, MainReal>(symbol(c"fsp_fuse_main_real")?),
            exit: std::mem::transmute::<*mut c_void, Exit>(symbol(c"fsp_fuse_exit")?),
            get_context: std::mem::transmute::<*mut c_void, GetContext>(symbol(
                c"fsp_fuse_get_context",
            )?),
        }
    };
    let env = Box::new(Env {
        environment: u32::from(b'W'),
        memalloc: malloc,
        memfree: free,
        daemonize,
        set_signal_handlers,
        conv_to_win_path: None,
        winpid_to_pid: None,
        reserved: [None; 2],
    });
    ENV.store(Box::into_raw(env), Ordering::Release);
    Ok(API.get_or_init(|| api))
}

/// Whether the WinFsp DLL is present, without mounting anything.
pub fn available() -> bool {
    load().is_ok()
}

/// A free drive letter, preferring H: for HOLO and then the end of the alphabet.
fn free_drive() -> io::Result<String> {
    // SAFETY: GetLogicalDrives has no preconditions.
    let used = unsafe { GetLogicalDrives() };
    std::iter::once(b'H')
        .chain((b'D'..=b'Z').rev())
        .find(|letter| used & (1 << (letter - b'A')) == 0)
        .map(|letter| format!("{}:", letter as char))
        .ok_or_else(|| io::Error::other("no free drive letter to mount the archive"))
}

/// Check a mount point such as "H:" and whether it is free.
fn drive(requested: &str) -> io::Result<String> {
    let letter = requested.trim_end_matches(['\\', '/']).to_ascii_uppercase();
    let bytes = letter.as_bytes();
    if bytes.len() != 2 || bytes[1] != b':' || !bytes[0].is_ascii_uppercase() || bytes[0] < b'D' {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "the mount point must be a drive letter from D: to Z:",
        ));
    }
    // SAFETY: GetLogicalDrives has no preconditions.
    if unsafe { GetLogicalDrives() } & (1 << (bytes[0] - b'A')) != 0 {
        return Err(io::Error::new(
            ErrorKind::AlreadyExists,
            format!("drive {letter} is already in use"),
        ));
    }
    Ok(letter)
}

/// A volume label from the archive name: at most 32 characters, without option separators.
fn label(archive: &Path) -> String {
    let stem = archive
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("HOLO");
    let clean: String = stem
        .chars()
        .map(|c| {
            if c == ',' || c == '\\' || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .take(32)
        .collect();
    let clean = clean.trim();
    if clean.is_empty() {
        "HOLO".into()
    } else {
        clean.into()
    }
}

fn request_exit() {
    EXIT_REQUESTED.store(true, Ordering::Release);
    let fuse = FUSE.load(Ordering::Acquire);
    if let (Some(api), false) = (API.get(), fuse.is_null()) {
        // SAFETY: `fuse` came from the running file system's context and stays valid until the
        // loop returns; fsp_fuse_exit only flags the loop to stop.
        unsafe { (api.exit)(ENV.load(Ordering::Acquire), fuse) };
    }
}

extern "system" fn console_handler(_event: u32) -> i32 {
    request_exit();
    1
}

/// Mount the archive read-only and serve it until stdin closes, a line arrives or Ctrl+C.
///
/// Prints `mounted\tH:` once the volume is ready.
fn open_readonly(archive: &Path, dictionaries: Option<&Path>) -> io::Result<ReadOnly> {
    let file = File::open(archive)?;
    let metadata = file.metadata()?;
    let modified = metadata.modified().ok();
    let snapshot = Snapshot {
        file: Arc::new(file),
        length: metadata.len(),
        offset: 0,
    };
    let first = RandomReader::new(Archive::open_with_dictionary_dir(
        snapshot.clone(),
        dictionaries,
    )?);
    let tree = Tree::new(
        first
            .entries()
            .enumerate()
            .map(|(index, entry)| (index, entry.path, entry.size)),
    );
    let seconds = modified
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .unwrap_or_default();
    Ok(ReadOnly {
        tree,
        pool: Pool {
            snapshot,
            dictionaries: dictionaries.map(Path::to_path_buf),
            state: Mutex::new((vec![first], 1)),
            returned: Condvar::new(),
        },
        time: Timespec {
            tv_sec: seconds.as_secs() as i64,
            tv_nsec: i64::from(seconds.subsec_nanos()),
        },
    })
}

pub fn mount(
    archive: &Path,
    mountpoint: Option<&str>,
    dictionaries: Option<&Path>,
    writable: bool,
) -> io::Result<()> {
    let api = load()?;
    let mountpoint = match mountpoint {
        Some(requested) => drive(requested)?,
        None => free_drive()?,
    };
    let (readonly, edited) = if writable {
        (None, Some(Writable::open(archive, dictionaries, true)?))
    } else {
        (Some(open_readonly(archive, dictionaries)?), None)
    };
    let state = Volume {
        readonly,
        writable: Mutex::new(edited),
        failed_deletions: Mutex::new(BTreeMap::new()),
        mountpoint: mountpoint.clone(),
    };
    if VOLUME.set(state).is_err() {
        return Err(io::Error::other(
            "an archive is already mounted by this process",
        ));
    }

    // The archive never changes while mounted, so Windows may cache names and sizes for good. SYSTEM
    // (uid 18) owns every item and everyone else may only read: Windows then refuses deletes and
    // writes itself, since WinFsp ignores a failed unlink when a deleted file closes.
    let permissions = if writable {
        "uid=-1,gid=-1,FileInfoTimeout=0,DirInfoTimeout=0,VolumeInfoTimeout=0,FlushOnCleanup"
    } else {
        "uid=18,gid=18,FileInfoTimeout=-1,DirInfoTimeout=-1,VolumeInfoTimeout=-1"
    };
    let options = format!(
        "volname={},{permissions},ExactFileSystemName=HOLO",
        label(archive)
    );
    let arguments: Vec<CString> = ["holo", &mountpoint, "-o", &options]
        .iter()
        .map(|argument| CString::new(*argument).map_err(io::Error::other))
        .collect::<io::Result<_>>()?;
    let mut argv: Vec<*mut c_char> = arguments
        .iter()
        .map(|argument| argument.as_ptr().cast_mut())
        .chain(Some(ptr::null_mut()))
        .collect();

    // SAFETY: the handler only flags the file system loop to stop.
    unsafe { SetConsoleCtrlHandler(Some(console_handler), 1) };
    std::thread::spawn(|| {
        let mut line = String::new();
        let _ = io::stdin().lock().read_line(&mut line);
        request_exit();
    });

    let mut operations = Operations {
        getattr: Some(getattr),
        mknod: Some(read_only_mknod),
        mkdir: Some(read_only_mkdir),
        unlink: Some(read_only_path),
        rmdir: Some(read_only_path),
        symlink: Some(read_only_pair),
        rename: Some(read_only_pair),
        link: Some(read_only_pair),
        chmod: Some(read_only_mkdir),
        chown: Some(read_only_mknod),
        truncate: Some(read_only_truncate),
        utime: Some(read_only_times),
        open: Some(open),
        read: Some(read),
        write: Some(read_only_write),
        statfs: Some(statfs),
        flush: Some(nothing),
        release: Some(nothing),
        setxattr: Some(read_only_setxattr),
        removexattr: Some(read_only_pair),
        opendir: Some(opendir),
        readdir: Some(readdir),
        releasedir: Some(nothing),
        init: Some(init),
        access: Some(access),
        create: Some(read_only_create),
        ftruncate: Some(read_only_ftruncate),
        fgetattr: Some(fgetattr),
        utimens: Some(read_only_utimens),
        getpath: Some(getpath),
        ..Operations::default()
    };
    if writable {
        editable::install(&mut operations);
    }
    // SAFETY: `argv` is NUL-terminated and outlives the call; `operations` matches the WinFsp
    // layout up to its size, and the environment stays allocated for the life of the process.
    let code = unsafe {
        (api.main_real)(
            ENV.load(Ordering::Acquire),
            (argv.len() - 1) as c_int,
            argv.as_mut_ptr(),
            &operations,
            size_of::<Operations>(),
            ptr::null_mut(),
        )
    };
    FUSE.store(ptr::null_mut(), Ordering::Release);
    let pending = volume()
        .writable
        .lock()
        .map_err(|_| io::Error::other("mount state failed"))?
        .take();
    if let Some(mut edited) = pending {
        edited.flush()?;
    }
    if code != 0 {
        return Err(io::Error::other(format!(
            "WinFsp could not mount the archive at {mountpoint} (code {code})"
        )));
    }
    volume().check_deletions()
}

fn volume() -> &'static Volume {
    VOLUME
        .get()
        .expect("the volume is set before WinFsp starts")
}

fn readonly() -> &'static ReadOnly {
    volume().readonly.as_ref().expect("read-only callbacks")
}

/// Run a callback, turning errors into negative errno values and panics into EIO.
fn guard(callback: impl FnOnce() -> Result<c_int, c_int>) -> c_int {
    match catch_unwind(AssertUnwindSafe(callback)) {
        Ok(Ok(value)) => value,
        Ok(Err(errno)) => -errno,
        Err(_) => -EIO,
    }
}

/// SAFETY: `path` must be NULL or a NUL-terminated string from WinFsp.
unsafe fn lookup(path: CPath) -> Result<usize, c_int> {
    if path.is_null() {
        return Err(ENOENT);
    }
    // SAFETY: guaranteed by the caller.
    let text = unsafe { CStr::from_ptr(path) }
        .to_str()
        .map_err(|_| ENOENT)?;
    readonly().tree.lookup(text).ok_or(ENOENT)
}

fn fill(id: usize, stat: &mut Stat) {
    let volume = readonly();
    *stat = Stat::default();
    let (mode, size) = match volume.tree.node(id).kind {
        Kind::Directory { .. } => (S_IFDIR | 0o555, 0),
        Kind::File { size, .. } => (S_IFREG | 0o444, size),
    };
    stat.st_mode = mode;
    stat.st_nlink = 1;
    stat.st_ino = id as u64 + 1;
    stat.st_size = size as i64;
    stat.st_blksize = BLOCK as i32;
    stat.st_blocks = size.div_ceil(512) as i64;
    stat.st_atim = volume.time;
    stat.st_mtim = volume.time;
    stat.st_ctim = volume.time;
    stat.st_birthtim = volume.time;
}

unsafe extern "C" fn getattr(path: CPath, stat: *mut Stat) -> c_int {
    guard(|| {
        // SAFETY: WinFsp passes a valid path and a writable stat buffer.
        let id = unsafe { lookup(path)? };
        fill(id, unsafe { &mut *stat });
        Ok(0)
    })
}

unsafe extern "C" fn fgetattr(path: CPath, stat: *mut Stat, info: *mut FileInfo) -> c_int {
    guard(|| {
        // SAFETY: WinFsp passes the file info it gave to open, or NULL.
        let id = match unsafe { info.as_ref() } {
            Some(info) if info.fh != 0 => info.fh as usize,
            _ => unsafe { lookup(path)? },
        };
        fill(id, unsafe { &mut *stat });
        Ok(0)
    })
}

unsafe extern "C" fn open(path: CPath, info: *mut FileInfo) -> c_int {
    guard(|| {
        // SAFETY: WinFsp passes a valid path and file info.
        let id = unsafe { lookup(path)? };
        let info = unsafe { &mut *info };
        if matches!(readonly().tree.node(id).kind, Kind::Directory { .. }) {
            return Err(EISDIR);
        }
        if info.flags & O_ACCMODE != 0 {
            return Err(EROFS);
        }
        info.fh = id as u64;
        info.bits |= KEEP_CACHE;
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
    guard(|| {
        // SAFETY: WinFsp passes the file info from open and a buffer of `size` bytes.
        let id = match unsafe { info.as_ref() } {
            Some(info) if info.fh != 0 => info.fh as usize,
            _ => unsafe { lookup(path)? },
        };
        let Kind::File { entry, .. } = readonly().tree.node(id).kind else {
            return Err(EISDIR);
        };
        let offset = u64::try_from(offset).map_err(|_| EINVAL)?;
        let size = size.min(i32::MAX as usize);
        let output = unsafe { std::slice::from_raw_parts_mut(buffer.cast::<u8>(), size) };
        match readonly().pool.read(entry, offset, output) {
            Ok(count) => Ok(count as c_int),
            Err(error) => {
                report(&format!("read failed at {offset}: {error}"));
                Err(EIO)
            }
        }
    })
}

unsafe extern "C" fn statfs(_path: CPath, stat: *mut Statvfs) -> c_int {
    guard(|| {
        let tree = &readonly().tree;
        // SAFETY: WinFsp passes a writable statvfs buffer.
        unsafe {
            stat.write(Statvfs {
                f_bsize: BLOCK,
                f_frsize: BLOCK,
                f_blocks: tree.total().div_ceil(BLOCK).max(1),
                f_bfree: 0,
                f_bavail: 0,
                f_files: tree.len() as u64,
                f_ffree: 0,
                f_favail: 0,
                f_fsid: 0,
                f_flag: 1,
                f_namemax: 255,
            })
        };
        Ok(0)
    })
}

unsafe extern "C" fn opendir(path: CPath, _info: *mut FileInfo) -> c_int {
    guard(|| {
        // SAFETY: WinFsp passes a valid path.
        let id = unsafe { lookup(path)? };
        match readonly().tree.node(id).kind {
            Kind::Directory { .. } => Ok(0),
            Kind::File { .. } => Err(ENOTDIR),
        }
    })
}

unsafe extern "C" fn readdir(
    path: CPath,
    buffer: *mut c_void,
    filler: Option<FillDir>,
    _offset: i64,
    _info: *mut FileInfo,
) -> c_int {
    guard(|| {
        let filler = filler.ok_or(EIO)?;
        // SAFETY: WinFsp passes a valid path.
        let id = unsafe { lookup(path)? };
        let tree = &readonly().tree;
        let Kind::Directory { children } = &tree.node(id).kind else {
            return Err(ENOTDIR);
        };
        let mut stat = Stat::default();
        fill(id, &mut stat);
        // SAFETY: the names are NUL-terminated and the stat outlives each call.
        unsafe {
            filler(buffer, c".".as_ptr(), &stat, 0);
            filler(buffer, c"..".as_ptr(), ptr::null(), 0);
        }
        for &child in children {
            let Ok(name) = CString::new(tree.node(child).name.as_str()) else {
                continue;
            };
            fill(child, &mut stat);
            // SAFETY: as above.
            if unsafe { filler(buffer, name.as_ptr(), &stat, 0) } != 0 {
                break;
            }
        }
        Ok(0)
    })
}

unsafe extern "C" fn access(path: CPath, mask: c_int) -> c_int {
    guard(|| {
        // SAFETY: WinFsp passes a valid path.
        unsafe { lookup(path)? };
        if mask & W_OK != 0 { Err(EROFS) } else { Ok(0) }
    })
}

unsafe extern "C" fn init(_connection: *mut c_void) -> *mut c_void {
    let api = API.get().expect("loaded before mounting");
    let env = ENV.load(Ordering::Acquire);
    // SAFETY: WinFsp provides the context of the file system being initialized.
    if let Some(context) = unsafe { (api.get_context)(env).as_ref() } {
        FUSE.store(context.fuse, Ordering::Release);
    }
    println!("mounted\t{}", volume().mountpoint);
    if EXIT_REQUESTED.load(Ordering::Acquire) {
        std::thread::spawn(request_exit);
    }
    ptr::null_mut()
}

unsafe extern "C" fn getpath(
    path: CPath,
    buffer: *mut c_char,
    size: usize,
    info: *mut FileInfo,
) -> c_int {
    guard(|| {
        // SAFETY: WinFsp passes the file info from open, or NULL, and a buffer of size bytes.
        let id = match unsafe { info.as_ref() } {
            Some(info) if info.fh != 0 => info.fh as usize,
            _ => unsafe { lookup(path)? },
        };
        let stored = readonly().tree.path(id);
        if stored.len() >= size {
            return Err(ENAMETOOLONG);
        }
        // SAFETY: the copy and the terminator fit in size bytes.
        unsafe {
            ptr::copy_nonoverlapping(stored.as_ptr(), buffer.cast::<u8>(), stored.len());
            *buffer.add(stored.len()) = 0;
        }
        Ok(0)
    })
}

unsafe extern "C" fn nothing(_path: CPath, _info: *mut FileInfo) -> c_int {
    0
}

unsafe extern "C" fn read_only_path(_path: CPath) -> c_int {
    -EROFS
}

unsafe extern "C" fn read_only_pair(_first: CPath, _second: CPath) -> c_int {
    -EROFS
}

unsafe extern "C" fn read_only_mkdir(_path: CPath, _mode: u32) -> c_int {
    -EROFS
}

unsafe extern "C" fn read_only_mknod(_path: CPath, _mode: u32, _device: u32) -> c_int {
    -EROFS
}

unsafe extern "C" fn read_only_truncate(_path: CPath, _size: i64) -> c_int {
    -EROFS
}

unsafe extern "C" fn read_only_times(_path: CPath, _times: *mut c_void) -> c_int {
    -EROFS
}

unsafe extern "C" fn read_only_utimens(_path: CPath, _times: *const c_void) -> c_int {
    -EROFS
}

unsafe extern "C" fn read_only_write(
    _path: CPath,
    _buffer: *const c_char,
    _size: usize,
    _offset: i64,
    _info: *mut FileInfo,
) -> c_int {
    -EROFS
}

unsafe extern "C" fn read_only_create(_path: CPath, _mode: u32, _info: *mut FileInfo) -> c_int {
    -EROFS
}

unsafe extern "C" fn read_only_ftruncate(_path: CPath, _size: i64, _info: *mut FileInfo) -> c_int {
    -EROFS
}

unsafe extern "C" fn read_only_setxattr(
    _path: CPath,
    _name: CPath,
    _value: *const c_char,
    _size: usize,
    _flags: c_int,
) -> c_int {
    -EROFS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structures_match_the_winfsp_headers() {
        assert_eq!(size_of::<Stat>(), 128);
        assert_eq!(std::mem::offset_of!(Stat, st_uid), 24);
        assert_eq!(std::mem::offset_of!(Stat, st_size), 40);
        assert_eq!(std::mem::offset_of!(Stat, st_blksize), 96);
        assert_eq!(std::mem::offset_of!(Stat, st_birthtim), 112);
        assert_eq!(size_of::<Statvfs>(), 88);
        assert_eq!(size_of::<FileInfo>(), 32);
        assert_eq!(std::mem::offset_of!(FileInfo, fh), 16);
        assert_eq!(size_of::<Env>(), 72);
        // 38 callbacks, the flag word padded to 8 bytes, then seven more callbacks.
        assert_eq!(std::mem::offset_of!(Operations, flags), 38 * 8);
        assert_eq!(size_of::<Operations>(), 38 * 8 + 8 + 7 * 8);
    }

    #[test]
    fn labels_and_drive_letters_are_checked() {
        assert_eq!(label(Path::new(r"C:\a\Fotos, 2024.holo")), "Fotos  2024");
        assert_eq!(label(Path::new(".holo")), ".holo");
        assert!(drive("c:").is_err());
        assert!(drive("HH:").is_err());
        assert!(drive("1:").is_err());
    }

    #[test]
    fn mounted_pool_reads_the_original_generation_after_publication() -> io::Result<()> {
        use crate::archive::{Container, PackOptions, Protection, pack_path_with_options};

        let work = tempfile::tempdir()?;
        let input = work.path().join("original.txt");
        let archive = work.path().join("mounted.holo");
        std::fs::write(&input, b"first")?;
        pack_path_with_options(
            &input,
            &archive,
            PackOptions {
                container: Container::V07(Protection::Normal),
                ..PackOptions::default()
            },
        )?;
        let file = File::open(&archive)?;
        let snapshot = Snapshot {
            length: file.metadata()?.len(),
            file: Arc::new(file),
            offset: 0,
        };
        let first = RandomReader::new(Archive::open(snapshot.clone())?);
        let pool = Pool {
            snapshot,
            dictionaries: None,
            state: Mutex::new((vec![first], 1)),
            returned: Condvar::new(),
        };
        let mut held = pool.take()?;
        std::fs::write(&input, b"other")?;
        crate::archive::replace_entry(&archive, "original.txt", &input, None)?;

        let mut bytes = [0; 5];
        assert_eq!(pool.read(0, 0, &mut bytes)?, 5);
        assert_eq!(&bytes, b"first");
        assert_eq!(held.read(0, 0, &mut bytes)?, 5);
        assert_eq!(&bytes, b"first");
        let mut published = Archive::open(File::open(archive)?)?;
        assert_eq!(published.read_range("original.txt", 0, &mut bytes)?, 5);
        assert_eq!(&bytes, b"other");
        Ok(())
    }
}
