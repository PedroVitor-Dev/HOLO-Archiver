use std::env;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use super::super::{Source, compiler::on_path, invalid};
use super::{copy_cartridge, inspect};

pub enum StaticSettings<'a> {
    Symbols(&'a Path),
    Elf(&'a Path),
}

#[derive(Serialize)]
pub struct StaticReport {
    pub files: usize,
    pub bytes: u64,
    pub entrypoint: u32,
}

pub fn static_source(
    source: &mut Source,
    destination: &Path,
    metadata: StaticSettings<'_>,
    tool: Option<&Path>,
    cancelled: &AtomicBool,
) -> io::Result<StaticReport> {
    check_cancelled(cancelled)?;
    let cart = inspect(source)?;
    if destination.symlink_metadata().is_ok() {
        return Err(io::Error::new(
            ErrorKind::AlreadyExists,
            "choose a new output directory",
        ));
    }
    if destination.file_name().is_none() {
        return Err(invalid("choose a named output directory"));
    }
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let work = tempfile::Builder::new()
        .prefix(".holo-n64-")
        .tempdir_in(parent)?;
    let input = match metadata {
        StaticSettings::Symbols(path) => {
            copy_limited(path, &work.path().join("symbols.toml"), 32 * 1024 * 1024)?;
            copy_cartridge(
                source,
                &mut File::create(work.path().join("game.z64"))?,
                Some(cart.byte_order),
                || check_cancelled(cancelled),
            )?;
            format!(
                "entrypoint = 0x{:08X}\nsymbols_file_path = \"symbols.toml\"\nrom_file_path = \"game.z64\"",
                cart.entrypoint
            )
        }
        StaticSettings::Elf(path) => {
            let elf = work.path().join("game.elf");
            copy_limited(path, &elf, 256 * 1024 * 1024)?;
            let mut header = [0; 28];
            File::open(elf)?.read_exact(&mut header)?;
            if !header.starts_with(b"\x7fELF\x01\x02")
                || header[18..20] != [0, 8]
                || header[24..28] != cart.entrypoint.to_be_bytes()
            {
                return Err(invalid(
                    "use a big-endian MIPS ELF with the cartridge entrypoint",
                ));
            }
            // N64Recomp's entrypoint override expects a boot section at the
            // cartridge ROM offset. Linked ELFs can start directly at .text.
            String::from("elf_path = \"game.elf\"")
        }
    };
    fs::write(
        work.path().join("recompile.toml"),
        format!("[input]\noutput_func_path = \"sources\"\n{input}\n"),
    )?;
    let tool = translator(tool)?;
    run(&tool, work.path(), cancelled)?;

    let sources = work.path().join("sources");
    let mut files = 0;
    let mut bytes = 0;
    let mut has_c = false;
    for member in fs::read_dir(&sources)? {
        let member = member?;
        let file = member.path();
        let extension = file.extension().and_then(OsStr::to_str);
        if !member.file_type()?.is_file() || !matches!(extension, Some("c" | "h" | "cpp" | "inl")) {
            return Err(invalid("unexpected output from N64Recomp"));
        }
        let size = member.metadata()?.len();
        files += 1;
        bytes += size;
        has_c |= extension == Some("c") && size > 0;
        if files > 16_384 || bytes > 512 * 1024 * 1024 {
            return Err(invalid("N64Recomp output exceeds the source export limit"));
        }
    }
    if !has_c || !sources.join("funcs.h").is_file() {
        return Err(invalid("N64Recomp did not produce translated C functions"));
    }
    check_cancelled(cancelled)?;
    renamore::rename_exclusive(&sources, destination)?;
    Ok(StaticReport {
        files,
        bytes,
        entrypoint: cart.entrypoint,
    })
}

fn copy_limited(source: &Path, destination: &Path, limit: u64) -> io::Result<()> {
    let file = File::open(source)?;
    if !file.metadata()?.is_file()
        || io::copy(&mut file.take(limit + 1), &mut File::create(destination)?)? > limit
    {
        return Err(invalid(
            "N64 reconstruction metadata exceeds its size limit",
        ));
    }
    Ok(())
}

fn translator(explicit: Option<&Path>) -> io::Result<PathBuf> {
    let name = if cfg!(windows) {
        "N64Recomp.exe"
    } else {
        "N64Recomp"
    };
    let path = explicit
        .map(Path::to_path_buf)
        .or_else(|| env::var_os("HOLO_N64_RECOMP").map(PathBuf::from))
        .or_else(|| {
            env::current_exe()
                .ok()?
                .parent()
                .map(|dir| dir.join(name))
                .filter(|tool| tool.is_file())
        })
        .or_else(|| on_path(OsStr::new(name)))
        .ok_or_else(|| {
            io::Error::new(
                ErrorKind::NotFound,
                "configure N64Recomp in tools/setup-n64.ps1 or pass --recompiler",
            )
        })?;
    let path = path.canonicalize()?;
    if !path.is_file() {
        return Err(invalid("N64Recomp must be a local executable file"));
    }
    Ok(path)
}

fn check_cancelled(cancelled: &AtomicBool) -> io::Result<()> {
    if cancelled.load(Ordering::Relaxed) {
        return Err(io::Error::new(
            ErrorKind::Interrupted,
            "N64 source export cancelled",
        ));
    }
    Ok(())
}

fn run(tool: &Path, work: &Path, cancelled: &AtomicBool) -> io::Result<()> {
    let log = File::create(work.join("n64recomp.log"))?;
    let mut command = Command::new(tool);
    command
        .current_dir(work)
        .arg("recompile.toml")
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    #[cfg(windows)]
    let job = super::super::compiler::windows::CompilerJob::limited(
        &mut command,
        4 * 1024 * 1024 * 1024,
    )?;
    let mut child = command.spawn()?;
    #[cfg(windows)]
    job.track(&mut child)?;
    let deadline = Instant::now() + Duration::from_secs(180);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancelled.load(Ordering::Relaxed) || Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            check_cancelled(cancelled)?;
            return Err(io::Error::new(
                ErrorKind::TimedOut,
                "N64Recomp exceeded its time limit",
            ));
        }
        thread::sleep(Duration::from_millis(25));
    };
    if !status.success() {
        let mut diagnostics = Vec::new();
        File::open(work.join("n64recomp.log"))?
            .take(8192)
            .read_to_end(&mut diagnostics)?;
        return Err(io::Error::other(format!(
            "N64Recomp failed ({status}): {}",
            String::from_utf8_lossy(&diagnostics).trim()
        )));
    }
    Ok(())
}
