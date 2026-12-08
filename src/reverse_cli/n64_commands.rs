use std::ffi::OsString;
use std::io::{self, ErrorKind, Read};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use holo_archiver::reverse::{Source, n64};

const USAGE: &str = "\
  holo reverse n64 inspect INPUT [--entry ENTRY] [--dict-dir CACHE]
  holo reverse n64 build INPUT NEW_EXE [--runtime FILE] [--core DLL]
    [--title TITLE] [--subtitle TEXT] [--play-label TEXT] [--palette PALETTE] [--art IMAGE] [--language TAG] [--progress]
  holo reverse n64 static INPUT NEW_DIRECTORY (--symbols TOML | --elf MIPS_ELF) [--recompiler FILE]
Each command supports archive entries and returns JSON. Build uses a local Windows x64 runtime.";

pub(super) fn run(args: &[OsString]) -> io::Result<()> {
    if args.is_empty() || matches!(args, [flag] if flag == "--help" || flag == "-h") {
        crate::lang::say!("{USAGE}");
        return Ok(());
    }
    let [verb, input, tail @ ..] = args else {
        return Err(argument());
    };
    let verb = super::super::utf8(verb)?;
    let mut tail = tail;
    let output = match verb {
        "inspect" => None,
        "build" | "static" => {
            let [file, rest @ ..] = tail else {
                return Err(argument());
            };
            tail = rest;
            Some(Path::new(file))
        }
        _ => return Err(argument()),
    };
    let mut options = Options::default();
    let mut entry = None;
    let mut dictionary = None;
    let mut progress = false;
    let mut cancel = false;
    while let Some((flag, rest)) = tail.split_first() {
        if flag == "--progress" && !progress && verb == "build" {
            progress = true;
            tail = rest;
            continue;
        }
        if flag == "--cancel-on-eof" && !cancel && output.is_some() {
            cancel = true;
            tail = rest;
            continue;
        }
        let [value, rest @ ..] = rest else {
            return Err(argument());
        };
        let flag = super::super::utf8(flag)?;
        match flag {
            "--entry" if entry.is_none() => entry = Some(super::super::utf8(value)?),
            "--dict-dir" if dictionary.is_none() => dictionary = Some(Path::new(value)),
            _ => options.set(verb, flag, value)?,
        }
        tail = rest;
    }
    if dictionary.is_some() && entry.is_none() {
        return Err(argument());
    }
    let source = &mut Source::open(Path::new(input), entry, dictionary)?;
    let Some(output) = output else {
        return super::write_json(io::stdout().lock(), &n64::inspect(source)?);
    };
    let cancelled = Arc::new(AtomicBool::new(false));
    if cancel {
        let signal = Arc::clone(&cancelled);
        std::thread::spawn(move || {
            let _ = io::copy(&mut io::stdin().lock().take(1), &mut io::sink());
            signal.store(true, Ordering::Relaxed);
        });
    }
    if verb == "static" {
        let metadata = options.metadata.ok_or_else(argument)?;
        let report = n64::static_source(source, output, metadata, options.translator, &cancelled)?;
        super::write_json(io::stdout().lock(), &report)
    } else {
        export(source, output, options, progress, &cancelled)
    }
}

#[derive(Default)]
struct Options<'a> {
    runtime: Option<&'a Path>,
    core: Option<&'a Path>,
    translator: Option<&'a Path>,
    metadata: Option<n64::StaticSettings<'a>>,
    title: Option<&'a str>,
    subtitle: Option<&'a str>,
    play: Option<&'a str>,
    palette: Option<&'a str>,
    art: Option<&'a Path>,
    language: Option<&'a str>,
}

impl<'a> Options<'a> {
    fn set(&mut self, verb: &str, flag: &str, value: &'a OsString) -> io::Result<()> {
        match (verb, flag) {
            ("build", "--runtime") if self.runtime.is_none() => {
                self.runtime = Some(Path::new(value))
            }
            ("build", "--core") if self.core.is_none() => self.core = Some(Path::new(value)),
            ("build", "--title") if self.title.is_none() => {
                self.title = Some(super::super::utf8(value)?)
            }
            ("build", "--subtitle") if self.subtitle.is_none() => {
                self.subtitle = Some(super::super::utf8(value)?)
            }
            ("build", "--play-label") if self.play.is_none() => {
                self.play = Some(super::super::utf8(value)?)
            }
            ("build", "--palette") if self.palette.is_none() => {
                self.palette = Some(super::super::utf8(value)?)
            }
            ("build", "--art") if self.art.is_none() => self.art = Some(Path::new(value)),
            ("build", "--language") if self.language.is_none() => {
                self.language = Some(super::super::utf8(value)?)
            }
            ("static", "--recompiler") if self.translator.is_none() => {
                self.translator = Some(Path::new(value))
            }
            ("static", "--symbols") if self.metadata.is_none() => {
                self.metadata = Some(n64::StaticSettings::Symbols(Path::new(value)))
            }
            ("static", "--elf") if self.metadata.is_none() => {
                self.metadata = Some(n64::StaticSettings::Elf(Path::new(value)))
            }
            _ => return Err(argument()),
        }
        Ok(())
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
fn export(
    source: &mut Source,
    output: &Path,
    options: Options<'_>,
    progress: bool,
    cancelled: &AtomicBool,
) -> io::Result<()> {
    use std::io::Write;
    let settings = n64::BuildSettings {
        runtime: options.runtime,
        core: options.core,
        title: options.title,
        subtitle: options.subtitle,
        play_label: options.play,
        palette: options.palette,
        art: options.art,
        language: Some(crate::lang::menu_tag(options.language)?),
    };
    let report = n64::build(
        source,
        output,
        &settings,
        cancelled,
        &|percent, phase, detail| {
            if progress {
                let _ = writeln!(
                    io::stdout().lock(),
                    "n64-progress\t{percent}\t{phase}\t{detail}"
                );
            }
        },
    )?;
    super::write_json(io::stdout().lock(), &report)
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
fn export(_: &mut Source, _: &Path, _: Options<'_>, _: bool, _: &AtomicBool) -> io::Result<()> {
    Err(io::Error::new(
        ErrorKind::Unsupported,
        "Nintendo 64 executable export requires Windows x64",
    ))
}

fn argument() -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, USAGE)
}
