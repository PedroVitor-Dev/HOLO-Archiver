use std::env;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::{Routine, invalid, unsupported, write_new};

#[derive(Clone, Copy)]
enum Driver {
    Clang,
    Msvc,
}

pub fn compile(routine: &Routine, output: &Path, compiler: Option<&Path>) -> io::Result<()> {
    let source = routine.c_source()?;
    let (tool, driver) = resolve_compiler(compiler)?;
    let work = tempfile::Builder::new()
        .prefix("holo-recompile-")
        .tempdir()?;
    fs::write(work.path().join("module.c"), source)?;
    let object_name = if cfg!(windows) {
        "module.obj"
    } else {
        "module.o"
    };
    let mut command = Command::new(tool);
    command
        .current_dir(work.path())
        .stdin(Stdio::null())
        .stdout(File::create(work.path().join("stdout"))?)
        .stderr(File::create(work.path().join("stderr"))?)
        .env_remove("CL")
        .env_remove("_CL_")
        .env_remove("CCC_OVERRIDE_OPTIONS");
    match driver {
        Driver::Clang => {
            command.args([
                "--no-default-config",
                "-std=c11",
                "-O2",
                "-ffreestanding",
                "-c",
                "module.c",
                "-o",
                object_name,
            ]);
        }
        Driver::Msvc => {
            command
                .args(["/nologo", "/c", "/TC", "/O2", "/GS-", "module.c"])
                .arg(format!("/Fo{object_name}"));
        }
    }
    #[cfg(windows)]
    let job = windows::CompilerJob::new(&mut command)?;
    let mut child = command.spawn()?;
    #[cfg(windows)]
    job.track(&mut child)?;

    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() >= Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                ErrorKind::TimedOut,
                "C compiler exceeded the 30-second limit",
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    if !status.success() {
        let mut diagnostics = String::new();
        for name in ["stderr", "stdout"] {
            let mut buffer = Vec::new();
            File::open(work.path().join(name))?
                .take(4096)
                .read_to_end(&mut buffer)?;
            diagnostics.push_str(&String::from_utf8_lossy(&buffer));
        }
        return Err(io::Error::other(format!(
            "C compiler failed ({status}): {}",
            diagnostics.trim()
        )));
    }
    let object = File::open(work.path().join(object_name))?;
    let len = object.metadata()?.len();
    if !(20..=4 * 1024 * 1024).contains(&len) {
        return Err(invalid("unexpected compiler object size"));
    }
    let mut bytes = Vec::new();
    object.take(4 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != len || !object_header(&bytes) {
        return Err(invalid(
            "C compiler output is not a supported relocatable object",
        ));
    }
    write_new(output, |file| {
        use std::io::Write;
        file.write_all(&bytes)
    })
}

fn resolve_compiler(explicit: Option<&Path>) -> io::Result<(PathBuf, Driver)> {
    if let Some(path) = explicit {
        if path.components().count() == 1 {
            let tool = on_path(path.as_os_str()).ok_or_else(|| {
                io::Error::new(ErrorKind::NotFound, "requested C compiler is not on PATH")
            })?;
            return Ok((tool, driver(path)?));
        }
        let tool = path.canonicalize()?;
        if !tool.is_file() {
            return Err(unsupported("compiler must be an installed executable"));
        }
        return Ok((tool, driver(path)?));
    }
    for name in if cfg!(windows) {
        ["clang.exe", "cl.exe"].as_slice()
    } else {
        ["clang"].as_slice()
    } {
        if let Some(path) = on_path(OsStr::new(name)) {
            return Ok((path, driver(Path::new(name))?));
        }
    }
    Err(io::Error::new(
        ErrorKind::NotFound,
        "install Clang or choose an installed compiler with --compiler",
    ))
}

fn on_path(name: &OsStr) -> Option<PathBuf> {
    let mut file = PathBuf::from(name);
    if cfg!(windows) && file.extension().is_none() {
        file.set_extension("exe");
    }
    env::split_paths(&env::var_os("PATH")?)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(&file))
        .find(|path| path.is_file())
}

fn driver(path: &Path) -> io::Result<Driver> {
    if cfg!(windows)
        && !path
            .extension()
            .is_none_or(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return Err(unsupported("choose a Clang or MSVC executable"));
    }
    let name = path
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    if name == "clang"
        || name.strip_prefix("clang-").is_some_and(|ver| {
            !ver.is_empty() && ver.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        })
    {
        Ok(Driver::Clang)
    } else if cfg!(windows) && matches!(name.as_str(), "cl" | "clang-cl") {
        Ok(Driver::Msvc)
    } else {
        Err(unsupported("choose Clang, clang-cl, or MSVC cl.exe"))
    }
}

fn object_header(bytes: &[u8]) -> bool {
    if cfg!(windows) {
        matches!(
            &bytes[..2],
            [0x4c, 0x01] | [0x64, 0x86] | [0x64, 0xaa] | [0xc4, 0x01]
        ) && bytes[2..4] != [0, 0]
            && bytes[16..18] == [0, 0] // COFF file without an image optional header.
    } else if cfg!(target_os = "macos") {
        matches!(&bytes[..4], b"\xcf\xfa\xed\xfe" | b"\xce\xfa\xed\xfe")
            && bytes[12..16] == [1, 0, 0, 0] // MH_OBJECT
    } else {
        bytes.starts_with(b"\x7fELF")
            && match bytes[5] {
                1 => bytes[16..18] == [1, 0],
                2 => bytes[16..18] == [0, 1],
                _ => false,
            }
    }
}

#[cfg(windows)]
mod windows {
    use std::io;
    use std::mem::size_of;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_JOB_MEMORY,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    pub(super) struct CompilerJob(OwnedHandle);

    impl CompilerJob {
        pub(super) fn new(command: &mut Command) -> io::Result<Self> {
            command.creation_flags(CREATE_NO_WINDOW);
            let raw = unsafe { CreateJobObjectW(null_mut(), null()) };
            if raw.is_null() {
                return Err(io::Error::last_os_error());
            }
            // The non-null handle is owned by this process and is closed once on drop.
            let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags =
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY;
            limits.JobMemoryLimit = 512 * 1024 * 1024;
            let configured = unsafe {
                SetInformationJobObject(
                    handle.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if configured == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(handle))
        }

        pub(super) fn track(&self, child: &mut Child) -> io::Result<()> {
            if unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle()) }
                != 0
            {
                return Ok(());
            }
            let err = io::Error::last_os_error();
            if child.try_wait()?.is_some() {
                return Ok(());
            }
            let _ = child.kill();
            let _ = child.wait();
            Err(err)
        }
    }
}
