use std::env;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::{Program, Routine, invalid, unsupported, write_new};

#[derive(Clone, Copy)]
enum Driver {
    Clang,
    Msvc,
}

#[derive(Clone, Copy)]
pub enum ProgramArtifact {
    Executable,
    LlvmIr,
}

#[derive(Clone, Copy)]
enum Artifact {
    Object,
    Program(ProgramArtifact),
}

impl Artifact {
    fn filename(self) -> &'static str {
        match self {
            Self::Object if cfg!(windows) => "module.obj",
            Self::Object => "module.o",
            Self::Program(ProgramArtifact::Executable) if cfg!(windows) => "program.exe",
            Self::Program(ProgramArtifact::Executable) => "program",
            Self::Program(ProgramArtifact::LlvmIr) => "program.ll",
        }
    }

    fn valid(self, bytes: &[u8]) -> bool {
        match self {
            Self::Object => object_header(bytes),
            Self::Program(ProgramArtifact::Executable) => executable_header(bytes),
            Self::Program(ProgramArtifact::LlvmIr) => std::str::from_utf8(bytes).is_ok_and(|ir| {
                ir.contains("target triple")
                    && ir.contains("define ")
                    && ir.contains("@holo_recompiled_program(")
            }),
        }
    }
}

pub fn compile(routine: &Routine, output: &Path, compiler: Option<&Path>) -> io::Result<()> {
    compile_c(&routine.c_source()?, output, compiler, Artifact::Object)
}

pub fn compile_program(
    program: &Program,
    output: &Path,
    compiler: Option<&Path>,
    artifact: ProgramArtifact,
) -> io::Result<()> {
    compile_c(
        &program.c_source(),
        output,
        compiler,
        Artifact::Program(artifact),
    )
}

fn compile_c(
    source: &str,
    output: &Path,
    compiler: Option<&Path>,
    artifact: Artifact,
) -> io::Result<()> {
    let (tool, driver) = resolve_compiler(compiler)?;
    let work = tempfile::Builder::new()
        .prefix("holo-recompile-")
        .tempdir()?;
    fs::write(work.path().join("module.c"), source)?;
    let artifact_name = artifact.filename();
    let mut command = Command::new(tool);
    command
        .current_dir(work.path())
        .stdin(Stdio::null())
        .stdout(File::create(work.path().join("stdout"))?)
        .stderr(File::create(work.path().join("stderr"))?)
        .env_remove("CL")
        .env_remove("_CL_")
        .env_remove("CCC_OVERRIDE_OPTIONS");
    match (driver, artifact) {
        (Driver::Clang, Artifact::Object) => {
            command.args([
                "--no-default-config",
                "-std=c11",
                "-O2",
                "-ffreestanding",
                "-c",
                "module.c",
                "-o",
                artifact_name,
            ]);
        }
        (Driver::Clang, Artifact::Program(kind)) => {
            command.args(["-std=c11", "-O2", "-fno-fast-math", "-ffp-contract=off"]);
            if matches!(kind, ProgramArtifact::LlvmIr) {
                command.args(["-S", "-emit-llvm"]);
            }
            command.args(["module.c", "-o", artifact_name]);
        }
        (Driver::Msvc, Artifact::Object) => {
            command
                .args(["/nologo", "/c", "/TC", "/O2", "/GS-", "module.c"])
                .arg(format!("/Fo{artifact_name}"));
        }
        (Driver::Msvc, Artifact::Program(ProgramArtifact::Executable)) => {
            command
                .args([
                    "/nologo",
                    "/std:c11",
                    "/TC",
                    "/O2",
                    "/fp:strict",
                    "module.c",
                ])
                .arg(format!("/Fe{artifact_name}"));
        }
        (Driver::Msvc, Artifact::Program(ProgramArtifact::LlvmIr)) => {
            return Err(unsupported("LLVM IR export requires the Clang driver"));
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
    let file = File::open(work.path().join(artifact_name))?;
    let len = file.metadata()?.len();
    let limit = if matches!(artifact, Artifact::Object) {
        4
    } else {
        16
    } * 1024
        * 1024;
    if !(20..=limit).contains(&len) {
        return Err(invalid("unexpected compiler output size"));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != len || !artifact.valid(&bytes) {
        return Err(invalid(
            "compiler output does not match the requested artifact or host",
        ));
    }
    write_new(output, |file| {
        use std::io::Write;
        #[cfg(unix)]
        if matches!(artifact, Artifact::Program(ProgramArtifact::Executable)) {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o700))?;
        }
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

pub(super) fn on_path(name: &OsStr) -> Option<PathBuf> {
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

pub(super) fn executable_header(bytes: &[u8]) -> bool {
    if cfg!(windows) {
        let Some(dos) = bytes.get(..64).filter(|dos| dos.starts_with(b"MZ")) else {
            return false;
        };
        let pe = u32::from_le_bytes(dos[60..64].try_into().unwrap()) as usize;
        let Some(header) = bytes.get(pe..).and_then(|tail| tail.get(..44)) else {
            return false;
        };
        let machine = u16::from_le_bytes(header[4..6].try_into().unwrap());
        let flags = u16::from_le_bytes(header[22..24].try_into().unwrap());
        let kind = u16::from_le_bytes(header[24..26].try_into().unwrap());
        let entry = u32::from_le_bytes(header[40..44].try_into().unwrap());
        pe >= 64
            && header.starts_with(b"PE\0\0")
            && flags & 0x2002 == 2
            && entry != 0
            && matches!(
                (std::env::consts::ARCH, machine, kind),
                ("x86_64", 0x8664, 0x20b) | ("aarch64", 0xaa64, 0x20b) | ("x86", 0x014c, 0x10b)
            )
    } else if cfg!(target_os = "macos") {
        bytes.starts_with(b"\xcf\xfa\xed\xfe")
            && bytes[12..16] == [2, 0, 0, 0]
            && matches!(
                (std::env::consts::ARCH, &bytes[4..8]),
                ("aarch64", [12, 0, 0, 1]) | ("x86_64", [7, 0, 0, 1])
            )
    } else {
        bytes.starts_with(b"\x7fELF")
            && bytes[5] == 1
            && matches!(&bytes[16..18], [2 | 3, 0])
            && matches!(
                (std::env::consts::ARCH, &bytes[18..20]),
                ("x86_64", [62, 0])
                    | ("aarch64", [183, 0])
                    | ("x86", [3, 0])
                    | ("riscv64", [243, 0])
            )
    }
}

#[cfg(windows)]
pub(super) mod windows {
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

    pub(in crate::reverse) struct CompilerJob(OwnedHandle);

    impl CompilerJob {
        pub(in crate::reverse) fn new(command: &mut Command) -> io::Result<Self> {
            Self::limited(command, 512 * 1024 * 1024)
        }

        pub(in crate::reverse) fn limited(
            command: &mut Command,
            max_bytes: usize,
        ) -> io::Result<Self> {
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
            limits.JobMemoryLimit = max_bytes;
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

        pub(in crate::reverse) fn track(&self, child: &mut Child) -> io::Result<()> {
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
