use std::env;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde::Serialize;
use sha2::{Digest, Sha256};

use super::super::compiler::on_path;
use super::super::gba::menu_text::MenuLanguage;
use super::super::gba::windows::{
    Launcher, append_file, check_binary, check_cancelled, compile_menu, menu_text, run_tool,
};
use super::super::{Source, invalid, write_new};
use super::{ByteOrder, copy_cartridge, inspect};

const RUNTIME: &str = "holo-n64-runtime.exe";
const CORE: &str = "mupen64plus_next_libretro.dll";
const MARKER: &[u8; 16] = b"HOLO-N64-EXE-001";
const ART_LIMIT: u64 = 12 * 1024 * 1024;

#[derive(Default)]
pub struct BuildSettings<'a> {
    pub runtime: Option<&'a Path>,
    pub core: Option<&'a Path>,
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
    execution: &'static str,
    checked_frames: u64,
    state_bytes: u64,
    audio_frames: u64,
    rom_sha256: String,
}

pub fn build(
    source: &mut Source,
    output: &Path,
    settings: &BuildSettings<'_>,
    cancelled: &AtomicBool,
    progress: &(dyn Fn(u8, &str, &str) + Sync),
) -> io::Result<BuildReport> {
    if output
        .extension()
        .is_none_or(|ext| !ext.eq_ignore_ascii_case("exe"))
    {
        return Err(invalid("choose an .exe output for the Nintendo 64 package"));
    }
    if output.symlink_metadata().is_ok() {
        return Err(io::Error::new(
            ErrorKind::AlreadyExists,
            "output already exists",
        ));
    }
    check_cancelled(cancelled)?;
    let cart = inspect(source)?;
    let language = MenuLanguage::load(settings.language)?;
    let default_title = language.format("Jogo de {0}", "Nintendo 64");
    let default_play = language.text("Jogar");
    let title = settings
        .title
        .or_else(|| (!cart.title.is_empty()).then_some(cart.title.as_str()))
        .unwrap_or(&default_title);
    let title = menu_text(title, 64, false)?;
    let subtitle = menu_text(settings.subtitle.unwrap_or(""), 108, true)?;
    let play_label = menu_text(settings.play_label.unwrap_or(&default_play), 24, false)?;
    let palette = settings.palette.unwrap_or("mint");
    if !matches!(palette, "mint" | "violet" | "blue" | "amber") {
        return Err(invalid("menu palette must be mint, violet, blue or amber"));
    }

    progress(2, "prepare", "");
    let work = tempfile::Builder::new().prefix("holo-n64-").tempdir()?;
    let runtime = work.path().join(RUNTIME);
    let core = work.path().join(CORE);
    let local_runtime = tool(settings.runtime, "HOLO_N64_RUNTIME", RUNTIME)?;
    let local_core = tool(settings.core, "HOLO_N64_CORE", CORE)?;
    check_binary(&local_runtime, false)?;
    check_binary(&local_core, true)?;
    fs::copy(local_runtime, &runtime)?;
    fs::copy(local_core, &core)?;
    let run = |args: &[&str]| {
        let mut command = Command::new(&runtime);
        command.current_dir(work.path()).args(args);
        run_tool(
            command,
            work.path(),
            Duration::from_secs(120),
            cancelled,
            &|_| {},
        )
    };
    if run(&["--holo-api"])?.trim() != "holo-n64 1" {
        return Err(invalid(
            "incompatible Nintendo 64 runtime; run tools/setup-n64.ps1",
        ));
    }

    let cartridge_name = match cart.byte_order {
        ByteOrder::Z64 => "cartridge.z64",
        ByteOrder::V64 => "cartridge.v64",
        ByteOrder::N64 => "cartridge.n64",
    };
    let cartridge = work.path().join(cartridge_name);
    let mut raw = File::create(&cartridge)?;
    copy_cartridge(source, &mut raw, None, || check_cancelled(cancelled))?;
    drop(raw);
    let mut sha = Sha256::new();
    let mut file = File::open(&cartridge)?;
    let mut buffer = vec![0; 256 * 1024];
    loop {
        check_cancelled(cancelled)?;
        let len = file.read(&mut buffer)?;
        if len == 0 {
            break;
        }
        sha.update(&buffer[..len]);
    }
    let rom_sha256: String = sha
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();

    progress(32, "verify", "");
    let mut probe = vec!["probe", cartridge_name, "--holo-library", CORE, "--frames"];
    if settings.art.is_some() {
        probe.push("120");
    } else {
        probe.extend(["900", "--out", "frame.ppm"]);
    }
    let log = run(&probe)?;
    let metrics = log
        .lines()
        .find_map(|line| line.strip_prefix("n64-verified\t"))
        .ok_or_else(|| {
            invalid("the Nintendo 64 runtime did not confirm native frames and save state")
        })?;
    let fields: Vec<_> = metrics
        .split('\t')
        .map(str::parse::<u64>)
        .collect::<Result<_, _>>()
        .map_err(|_| invalid("invalid Nintendo 64 runtime report"))?;
    let [checked_frames, state_bytes, audio_frames] = fields.as_slice() else {
        return Err(invalid("incomplete Nintendo 64 runtime report"));
    };
    if *checked_frames == 0 || *state_bytes == 0 {
        return Err(invalid(
            "Nintendo 64 validation produced no video or save state",
        ));
    }

    progress(83, "art", "");
    let artwork = if let Some(path) = settings.art {
        let mut input = File::open(path)?.take(ART_LIMIT + 1);
        let mut output = File::create(work.path().join("chosen-image"))?;
        if io::copy(&mut input, &mut output)? > ART_LIMIT {
            return Err(invalid("artwork exceeds 12 MiB"));
        }
        "chosen"
    } else if work.path().join("frame.ppm").is_file() {
        "capture"
    } else {
        "default"
    };
    progress(92, "menu", "");
    let launcher = compile_menu(work.path(), artwork, cancelled, Launcher::N64, &language)?;
    let manifest = serde_json::to_vec(&Menu {
        title,
        subtitle,
        play_label,
        palette,
        rom_sha256: &rom_sha256,
        rom_size: cart.size,
    })?;
    check_cancelled(cancelled)?;
    progress(97, "publish", "");
    write_new(output, |file| {
        let launch_len = append_file(&launcher, file, cancelled)?;
        let runtime_len = append_file(&runtime, file, cancelled)?;
        let library_len = append_file(&core, file, cancelled)?;
        file.write_all(&manifest)?;
        for size in [launch_len, runtime_len, library_len, manifest.len() as u32] {
            file.write_all(&size.to_le_bytes())?;
        }
        check_cancelled(cancelled)?;
        file.write_all(MARKER)
    })?;
    progress(100, "ready", "");
    Ok(BuildReport {
        execution: "mips-dynarec",
        checked_frames: *checked_frames,
        state_bytes: *state_bytes,
        audio_frames: *audio_frames,
        rom_sha256,
    })
}

fn tool(explicit: Option<&Path>, variable: &str, name: &str) -> io::Result<PathBuf> {
    let path = explicit
        .map(Path::to_path_buf)
        .or_else(|| env::var_os(variable).map(PathBuf::from))
        .or_else(|| {
            env::current_exe()
                .ok()?
                .parent()
                .map(|dir| dir.join(name))
                .filter(|file| file.is_file())
        })
        .or_else(|| on_path(OsStr::new(name)))
        .ok_or_else(|| {
            io::Error::new(
                ErrorKind::NotFound,
                format!("configure {name} with tools/setup-n64.ps1"),
            )
        })?;
    let path = path.canonicalize()?;
    if !path.is_file() {
        return Err(invalid("select a local Nintendo 64 tool file"));
    }
    Ok(path)
}
