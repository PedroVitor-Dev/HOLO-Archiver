use std::env;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use sha2::{Digest, Sha256};

use super::super::compiler::{executable_header, on_path, windows::CompilerJob};
use super::super::{Source, invalid, write_new};
use super::inspect;
use super::menu_text::MenuLanguage;

const API: &str = "holo-gba 5";
const CHECK_FRAMES: u32 = 120;
const ARTIFACT_LIMIT: u64 = 256 * 1024 * 1024;
const BUILD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const TOOL_TIMEOUT: Duration = Duration::from_secs(120);
const PACKAGE_MARKER: &[u8; 16] = b"HOLO-GBA-EXE-001";
const SHARED_MENU: &str = include_str!("../../../studio/GbaMenu.cs");
const MENU_HOST: &str = include_str!("gba_launcher.cs");
const MENU_OPTIONS: &str = include_str!("gba_options.cs");
const MENU_CONTROLS: &str = include_str!("gba_controls.cs");
const ARTWORK_TOOL: &str = include_str!("gba_artwork.cs");
const ART_LIMIT: u64 = 12 * 1024 * 1024;
const BACKEND_LICENSE: &str = include_str!("../../../tools/gba-recomp.LICENSE.txt");
const GAMEPAD_LICENSE: &str = include_str!("../../../tools/gba-input.LICENSE.txt");
const STATE_LICENSE: &str = include_str!("../../../tools/gba-state.LICENSE.txt");
const BACKEND_NAME: &str = "holo-gba-recomp.exe";

#[derive(Clone, Copy)]
pub(in crate::reverse) enum Launcher {
    Gba,
    N64,
}

pub struct BuildSettings<'a> {
    pub backend: Option<&'a Path>,
    pub compiler: Option<&'a Path>,
    pub title: Option<&'a str>,
    pub subtitle: Option<&'a str>,
    pub play_label: Option<&'a str>,
    pub palette: Option<&'a str>,
    pub art: Option<&'a Path>,
    /// The HOLO language tag of the menu, such as `es`; none keeps Portuguese.
    pub language: Option<&'a str>,
}

#[derive(Serialize)]
struct Menu<'a> {
    title: &'a str,
    subtitle: &'a str,
    play_label: &'a str,
    palette: &'a str,
    rom_sha256: &'a str,
    rom_size: u64,
}

#[derive(Serialize)]
pub struct BuildReport {
    pub blocks: u64,
    pub instructions: u64,
    pub checked_frames: u32,
    pub native_dispatches: u64,
    pub fallback_steps: u64,
    pub rom_sha256: String,
}

pub type Progress = dyn Fn(u8, &str, &str) + Sync;

pub fn build(
    source: &mut Source,
    output: &Path,
    settings: &BuildSettings<'_>,
    cancelled: &AtomicBool,
    progress: &Progress,
) -> io::Result<BuildReport> {
    if output
        .extension()
        .is_none_or(|ext| !ext.eq_ignore_ascii_case("exe"))
    {
        return Err(invalid("choose a .exe output for the GBA package"));
    }
    match output.symlink_metadata() {
        Ok(_) => {
            return Err(io::Error::new(
                ErrorKind::AlreadyExists,
                "output already exists",
            ));
        }
        Err(error) if error.kind() == ErrorKind::NotFound => (),
        Err(error) => return Err(error),
    }
    check_cancelled(cancelled)?;
    progress(1, "prepare", "");
    let cartridge = inspect(source)?;
    let language = MenuLanguage::load(settings.language)?;
    let default_title = language.format("Jogo de {0}", "Game Boy Advance");
    let default_play = language.text("Jogar");
    let title = settings
        .title
        .or_else(|| (!cartridge.title.is_empty()).then_some(cartridge.title.as_str()))
        .unwrap_or(&default_title);
    let title = menu_text(title, 64, false)?;
    let subtitle = menu_text(settings.subtitle.unwrap_or(""), 108, true)?;
    let play_label = menu_text(settings.play_label.unwrap_or(&default_play), 24, false)?;
    let palette = settings.palette.unwrap_or("mint");
    if !matches!(palette, "mint" | "violet" | "blue" | "amber") {
        return Err(invalid("menu palette must be mint, violet, blue or amber"));
    }

    let backend_source = find_backend(settings.backend)?;
    let clang = find_clang(settings.compiler)?;
    let work = tempfile::Builder::new().prefix("holo-gba-").tempdir()?;
    let backend = work.path().join(BACKEND_NAME);
    fs::copy(backend_source, &backend)?;
    check_binary(&backend, false)?;
    let runtime = |args: &[&str]| {
        let mut command = Command::new(&backend);
        command.current_dir(work.path()).args(args);
        // Discard inherited diagnostics, profiling overrides and compiler options that affect output.
        for (key, _) in env::vars_os() {
            let name = key.to_string_lossy().to_ascii_uppercase();
            if name.starts_with("RECOMP_")
                || name.starts_with("GBA_RECOMP_")
                || matches!(name.as_str(), "CL" | "_CL_" | "CCC_OVERRIDE_OPTIONS")
            {
                command.env_remove(key);
            }
        }
        command
            .env("HOLO_GBA_PROGRESS", "1")
            .env("GBA_RECOMP_CC", &clang)
            .env("RECOMP_JOBS", "4");
        command
    };
    let quiet = |_: &str| {};
    if run_tool(
        runtime(&["--holo-api"]),
        work.path(),
        TOOL_TIMEOUT,
        cancelled,
        &quiet,
    )?
    .trim()
        != API
    {
        return Err(invalid(
            "incompatible GBA backend. Prepare it with tools/setup-gba.ps1",
        ));
    }
    let mut copy = File::create(work.path().join("cartridge.gba"))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    for offset in (0..cartridge.size).step_by(buffer.len()) {
        check_cancelled(cancelled)?;
        let len = (cartridge.size - offset).min(buffer.len() as u64) as usize;
        source.read(offset, &mut buffer[..len])?;
        copy.write_all(&buffer[..len])?;
        hash.update(&buffer[..len]);
    }
    drop(copy);
    let rom_sha256: String = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();

    progress(5, "profile", "");
    let translated = run_tool(
        runtime(&["build", "cartridge.gba", "--ram"]),
        work.path(),
        BUILD_TIMEOUT,
        cancelled,
        &|line| report_backend(line, progress),
    )?;
    let blocks = metric(&translated, "blocks: ")?;
    let instructions = metric(&translated, "instructions: ")?;
    if blocks == 0 || instructions == 0 {
        return Err(invalid("the GBA backend did not generate native code"));
    }
    let dll = work.path().join("out/cartridge.dll");
    check_binary(&dll, true)?;

    progress(85, "verify", "");
    let frames = CHECK_FRAMES.to_string();
    let verified = run_tool(
        runtime(&["verify", "cartridge.gba", "--reuse", "--frames", &frames]),
        work.path(),
        TOOL_TIMEOUT,
        cancelled,
        &quiet,
    )?;
    if !verified
        .lines()
        .any(|line| line.starts_with("verify MATCH "))
    {
        return Err(invalid(
            "the GBA differential check did not confirm a matching frame",
        ));
    }
    let executed = run_tool(
        runtime(&["runc", "cartridge.gba", "--frames", &frames]),
        work.path(),
        TOOL_TIMEOUT,
        cancelled,
        &quiet,
    )?;
    let native_dispatches = metric(&executed, "native_blocks: ")?;
    let fallback_steps = metric(&executed, "fallback_steps: ")?;
    if native_dispatches == 0 || metric(&executed, "frames: ")? < u64::from(CHECK_FRAMES) {
        return Err(invalid(
            "verification did not execute the requested GBA frames with native code",
        ));
    }

    progress(90, "art", "");
    let artwork = if let Some(path) = settings.art {
        let mut input = File::open(path)?.take(ART_LIMIT + 1);
        let mut output = File::create(work.path().join("chosen-image"))?;
        if io::copy(&mut input, &mut output)? > ART_LIMIT {
            return Err(invalid("GBA artwork exceeds 12 MiB"));
        }
        "chosen"
    } else {
        match run_tool(
            runtime(&[
                "runc",
                "cartridge.gba",
                "--frames",
                "900",
                "--out",
                "frame.ppm",
            ]),
            work.path(),
            Duration::from_secs(20),
            cancelled,
            &quiet,
        ) {
            Ok(_) if work.path().join("frame.ppm").is_file() => "capture",
            Err(error) if error.kind() == ErrorKind::Interrupted => return Err(error),
            _ => "default",
        }
    };
    progress(94, "menu", "");
    let launcher = compile_menu(work.path(), artwork, cancelled, Launcher::Gba, &language)?;
    let manifest = serde_json::to_vec(&Menu {
        title,
        subtitle,
        play_label,
        palette,
        rom_sha256: &rom_sha256,
        rom_size: cartridge.size,
    })?;

    check_cancelled(cancelled)?;
    progress(97, "publish", "");
    write_new(output, |out| {
        let mut lengths = [0u32; 3];
        for (path, length) in [&launcher, &backend, &dll].into_iter().zip(&mut lengths) {
            *length = append_file(path, out, cancelled)?;
        }
        out.write_all(&manifest)?;
        for length in lengths.into_iter().chain([manifest.len() as u32]) {
            out.write_all(&length.to_le_bytes())?;
        }
        out.write_all(PACKAGE_MARKER)?;
        check_cancelled(cancelled)
    })?;
    progress(100, "ready", "");
    Ok(BuildReport {
        blocks,
        instructions,
        checked_frames: CHECK_FRAMES,
        native_dispatches,
        fallback_steps,
        rom_sha256,
    })
}

pub(in crate::reverse) fn menu_text(text: &str, units: usize, optional: bool) -> io::Result<&str> {
    let text = text.trim();
    if (!optional && text.is_empty())
        || text.encode_utf16().count() > units
        || text.chars().any(char::is_control)
    {
        return Err(invalid(format!(
            "menu text must fit in {units} UTF-16 units on one line"
        )));
    }
    Ok(text)
}

fn find_backend(explicit: Option<&Path>) -> io::Result<PathBuf> {
    let path = explicit
        .map(Path::to_path_buf)
        .or_else(|| env::var_os("HOLO_GBA_BACKEND").map(PathBuf::from))
        .or_else(|| {
            env::current_exe()
                .ok()?
                .parent()
                .map(|dir| dir.join(BACKEND_NAME))
                .filter(|file| file.is_file())
        })
        .or_else(|| {
            env::var_os("LOCALAPPDATA").map(|data| {
                PathBuf::from(data)
                    .join("HOLO/GBA/tools")
                    .join(BACKEND_NAME)
            })
        });
    let Some(path) = path.filter(|file| file.is_file()) else {
        return Err(io::Error::new(
            ErrorKind::NotFound,
            "GBA backend is missing. Run tools/setup-gba.ps1 and choose --backend if necessary",
        ));
    };
    path.canonicalize()
}

fn find_clang(explicit: Option<&Path>) -> io::Result<PathBuf> {
    let selected = explicit
        .map(Path::to_path_buf)
        .or_else(|| env::var_os("HOLO_GBA_CC").map(PathBuf::from))
        .or_else(|| on_path(OsStr::new("clang")));
    let path = selected
        .and_then(|path| {
            if path.components().count() == 1 {
                on_path(path.as_os_str())
            } else {
                Some(path)
            }
        })
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        })
        .ok_or_else(|| {
            io::Error::new(
                ErrorKind::NotFound,
                "choose an installed Clang with --compiler or set HOLO_GBA_CC",
            )
        })?;
    path.canonicalize()
}

pub(in crate::reverse) fn check_binary(path: &Path, dll: bool) -> io::Result<()> {
    let file = File::open(path)?;
    let size = file.metadata()?.len();
    if !(64..=ARTIFACT_LIMIT).contains(&size) {
        return Err(invalid("unexpected GBA executable size"));
    }
    let mut header = Vec::new();
    file.take(64 * 1024).read_to_end(&mut header)?;
    let valid = if dll {
        header
            .get(60..64)
            .and_then(|offset| {
                let start = u32::from_le_bytes(offset.try_into().ok()?) as usize;
                (start >= 64)
                    .then(|| header.get(start..)?.get(..26))
                    .flatten()
            })
            .is_some_and(|pe| {
                header.starts_with(b"MZ")
                    && pe.starts_with(b"PE\0\0")
                    && pe[4..6] == [0x64, 0x86]
                    && pe[24..26] == [0x0b, 0x02]
                    && u16::from_le_bytes([pe[22], pe[23]]) & 0x2002 == 0x2002
            })
    } else {
        executable_header(&header)
    };
    if !valid {
        return Err(invalid("the game backend requires Windows x64 binaries"));
    }
    Ok(())
}

pub(in crate::reverse) fn compile_menu(
    work: &Path,
    artwork: &str,
    cancelled: &AtomicBool,
    platform: Launcher,
    language: &MenuLanguage,
) -> io::Result<PathBuf> {
    let root = env::var_os("WINDIR").ok_or_else(|| invalid("Windows directory is unavailable"))?;
    let framework = PathBuf::from(root).join("Microsoft.NET/Framework64/v4.0.30319");
    let compiler = framework.join("csc.exe");
    if !compiler.is_file() {
        return Err(io::Error::new(
            ErrorKind::NotFound,
            ".NET Framework 4.x menu compiler is missing",
        ));
    }
    fs::write(work.join("GbaArtwork.cs"), ARTWORK_TOOL)?;
    let mut artist = Command::new(&compiler);
    artist.current_dir(work).args([
        "/nologo",
        "/target:exe",
        "/platform:x64",
        "/codepage:65001",
        "/utf8output",
        "/reference:System.Drawing.dll",
        "/out:artwork.exe",
        "GbaArtwork.cs",
    ]);
    let quiet = |_: &str| {};
    run_tool(artist, work, TOOL_TIMEOUT, cancelled, &quiet)?;
    let mut artist = Command::new(work.join("artwork.exe"));
    artist.current_dir(work).arg(artwork);
    run_tool(artist, work, TOOL_TIMEOUT, cancelled, &quiet)?;

    fs::write(work.join("GbaMenu.cs"), SHARED_MENU)?;
    fs::write(work.join("GbaLauncher.cs"), MENU_HOST)?;
    fs::write(work.join("GbaOptions.cs"), MENU_OPTIONS)?;
    fs::write(work.join("GbaControls.cs"), MENU_CONTROLS)?;
    fs::write(work.join("GameText.cs"), language.csharp())?;
    let mut command = Command::new(compiler);
    command.current_dir(work).args([
        "/nologo",
        "/target:winexe",
        "/platform:x64",
        "/codepage:65001",
        "/utf8output",
        "/optimize+",
        "/warnaserror",
        "/win32icon:game.ico",
        "/out:menu.exe",
        "GbaMenu.cs",
        "GbaLauncher.cs",
        "GbaOptions.cs",
        "GbaControls.cs",
        "GameText.cs",
    ]);
    let notices: &[(&str, &str)] = match platform {
        Launcher::Gba => &[
            ("GbaRuntime.LICENSE.txt", BACKEND_LICENSE),
            ("GbaInput.LICENSE.txt", GAMEPAD_LICENSE),
            ("GbaState.LICENSE.txt", STATE_LICENSE),
        ],
        Launcher::N64 => {
            command.arg("/define:HOLO_N64");
            &[(
                "N64Runtime.NOTICE.txt",
                include_str!("../../../tools/n64-runtime/NOTICE.txt"),
            )]
        }
    };
    for (name, text) in notices {
        fs::write(work.join(name), text)?;
        command.arg(format!("/resource:{name},{name}"));
    }
    if work.join("cover.png").is_file() {
        command.arg("/resource:cover.png,GbaCover.png");
    }
    command.arg("/resource:game.ico,GbaIcon.ico");
    for reference in [
        "System.Runtime.Serialization.dll",
        "System.Xaml.dll",
        "WPF/WindowsBase.dll",
        "WPF/PresentationCore.dll",
        "WPF/PresentationFramework.dll",
    ] {
        let mut arg = std::ffi::OsString::from("/reference:");
        arg.push(framework.join(reference));
        command.arg(arg);
    }
    run_tool(command, work, TOOL_TIMEOUT, cancelled, &quiet)?;
    Ok(work.join("menu.exe"))
}

pub(in crate::reverse) fn append_file(
    path: &Path,
    output: &mut File,
    cancelled: &AtomicBool,
) -> io::Result<u32> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    if !(64..=ARTIFACT_LIMIT).contains(&size) {
        return Err(invalid("unexpected GBA package member size"));
    }
    let mut copy = (&mut file).take(size);
    let mut buffer = vec![0; 256 * 1024];
    while copy.limit() != 0 {
        check_cancelled(cancelled)?;
        let read = copy.read(&mut buffer)?;
        if read == 0 {
            return Err(invalid("a GBA package member was truncated"));
        }
        output.write_all(&buffer[..read])?;
    }
    Ok(size as u32)
}

pub(in crate::reverse) fn check_cancelled(cancelled: &AtomicBool) -> io::Result<()> {
    if cancelled.load(Ordering::Relaxed) {
        return Err(io::Error::new(
            ErrorKind::Interrupted,
            "GBA build cancelled",
        ));
    }
    Ok(())
}

pub(in crate::reverse) fn run_tool(
    mut command: Command,
    work: &Path,
    timeout: Duration,
    cancelled: &AtomicBool,
    line_callback: &(dyn Fn(&str) + Sync),
) -> io::Result<String> {
    check_cancelled(cancelled)?;
    let diagnostics = tempfile::NamedTempFile::new_in(work)?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(diagnostics.reopen()?);
    let job = CompilerJob::limited(&mut command, 4 * 1024 * 1024 * 1024)?;
    let mut child = command.spawn()?;
    job.track(&mut child)?;
    let reader = BufReader::new(child.stdout.take().expect("piped output"));
    let (status, stdout) = thread::scope(|scope| {
        let output = scope.spawn(|| -> io::Result<String> {
            let mut captured = String::new();
            let mut previous_progress = String::new();
            for line in reader.lines() {
                let line = line?;
                if line.starts_with("holo-gba\t") {
                    if line != previous_progress {
                        line_callback(&line);
                        previous_progress = line;
                    }
                } else if captured.len() < 64 * 1024 {
                    captured.push_str(&line);
                    captured.push('\n');
                }
            }
            Ok(captured)
        });
        let start = Instant::now();
        let status = (|| {
            loop {
                check_cancelled(cancelled)?;
                if let Some(status) = child.try_wait()? {
                    return Ok(status);
                }
                if start.elapsed() >= timeout {
                    return Err(io::Error::new(
                        ErrorKind::TimedOut,
                        "game tool exceeded its time limit",
                    ));
                }
                thread::sleep(Duration::from_millis(40));
            }
        })();
        // Closing the job also terminates compiler workers and closes their inherited pipes.
        drop(job);
        if status.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        (
            status,
            output
                .join()
                .map_err(|_| io::Error::other("game output reader stopped"))
                .and_then(|output| output),
        )
    });
    let status = status?;
    let stdout = stdout?;
    if !status.success() {
        let mut bytes = Vec::new();
        diagnostics
            .reopen()?
            .take(16 * 1024)
            .read_to_end(&mut bytes)?;
        let stderr = String::from_utf8_lossy(&bytes);
        return Err(io::Error::other(format!(
            "game tool failed ({status})\n{}\n{}",
            stderr.trim(),
            stdout.trim()
        )));
    }
    Ok(stdout)
}

fn metric(log: &str, field: &str) -> io::Result<u64> {
    log.lines()
        .find_map(|line| {
            line.split_once(field)?
                .1
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        })
        .ok_or_else(|| invalid(format!("GBA backend did not report {}", field.trim())))
}

fn report_backend(line: &str, progress: &Progress) {
    let mut fields = line.splitn(3, '\t');
    if fields.next() != Some("holo-gba") {
        return;
    }
    let Some(percent) = fields
        .next()
        .and_then(|text| text.parse::<u8>().ok())
        .filter(|&pct| pct <= 100)
    else {
        return;
    };
    let message = fields.next().unwrap_or("");
    let (phase, detail) = if message.starts_with("forging native") {
        (
            "compile",
            message
                .split_once(" — ")
                .and_then(|(_, units)| units.split_whitespace().next())
                .unwrap_or(""),
        )
    } else if message.starts_with("linking") || percent == 100 {
        ("link", "")
    } else if message.starts_with("translating") {
        (
            "translate",
            message
                .split_once(" — ")
                .and_then(|(_, units)| units.split_whitespace().next())
                .unwrap_or(""),
        )
    } else if message.starts_with("charting") || message.starts_with("map drawn") {
        ("analyze", "")
    } else {
        ("profile", "")
    };
    progress((5 + u16::from(percent) * 79 / 100) as u8, phase, detail);
}
