use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::Path;

use holo_archiver::reverse::{Source, gba};

const USAGE: &str = "\
  holo reverse gba inspect INPUT [--entry ENTRY] [--dict-dir CACHE]
  holo reverse gba build INPUT NEW_EXE [--entry ENTRY] [--dict-dir CACHE]
    [--backend FILE] [--compiler CLANG] [--title TITLE] [--subtitle TEXT]
    [--play-label TEXT] [--palette mint|violet|blue|amber] [--art IMAGE] [--language TAG] [--progress]
Both commands return JSON. Build runs on Windows x64 with local tools only.";

pub(super) fn run(args: &[OsString]) -> io::Result<()> {
    if args.is_empty() || matches!(args, [flag] if flag == "--help" || flag == "-h") {
        crate::lang::say!("{USAGE}");
        return Ok(());
    }
    let [verb, input, tail @ ..] = args else {
        return Err(argument());
    };
    let (output, tail) = match super::super::utf8(verb)? {
        "inspect" => (None, tail),
        "build" => {
            let [output, rest @ ..] = tail else {
                return Err(argument());
            };
            (Some(Path::new(output)), rest)
        }
        _ => return Err(argument()),
    };

    let mut entry = None;
    let mut dictionary = None;
    let mut build = Options::default();
    let mut tail = tail;
    while let Some((flag, rest)) = tail.split_first() {
        if output.is_some() && *flag == "--progress" && !build.progress {
            build.progress = true;
            tail = rest;
            continue;
        }
        if output.is_some() && *flag == "--cancel-on-eof" && !build.cancel_on_eof {
            build.cancel_on_eof = true;
            tail = rest;
            continue;
        }
        let [value, rest @ ..] = rest else {
            return Err(argument());
        };
        match super::super::utf8(flag)? {
            "--entry" if entry.is_none() => entry = Some(super::super::utf8(value)?),
            "--dict-dir" if dictionary.is_none() => dictionary = Some(Path::new(value)),
            option if output.is_some() => build.set(option, value)?,
            _ => return Err(argument()),
        }
        tail = rest;
    }
    if dictionary.is_some() && entry.is_none() {
        return Err(argument());
    }
    let mut source = Source::open(Path::new(input), entry, dictionary)?;
    match output {
        None => super::write_json(io::stdout().lock(), &gba::inspect(&mut source)?),
        Some(output) => export(&mut source, output, build),
    }
}

#[derive(Default)]
struct Options<'a> {
    backend: Option<&'a Path>,
    compiler: Option<&'a Path>,
    title: Option<&'a str>,
    subtitle: Option<&'a str>,
    play_label: Option<&'a str>,
    palette: Option<&'a str>,
    art: Option<&'a Path>,
    language: Option<&'a str>,
    progress: bool,
    cancel_on_eof: bool,
}

impl<'a> Options<'a> {
    fn set(&mut self, name: &str, value: &'a std::ffi::OsStr) -> io::Result<()> {
        match name {
            "--backend" if self.backend.is_none() => self.backend = Some(Path::new(value)),
            "--compiler" if self.compiler.is_none() => self.compiler = Some(Path::new(value)),
            "--title" if self.title.is_none() => self.title = Some(super::super::utf8(value)?),
            "--subtitle" if self.subtitle.is_none() => {
                self.subtitle = Some(super::super::utf8(value)?)
            }
            "--play-label" if self.play_label.is_none() => {
                self.play_label = Some(super::super::utf8(value)?)
            }
            "--palette" if self.palette.is_none() => {
                self.palette = Some(super::super::utf8(value)?)
            }
            "--art" if self.art.is_none() => self.art = Some(Path::new(value)),
            "--language" if self.language.is_none() => {
                self.language = Some(super::super::utf8(value)?)
            }
            _ => return Err(argument()),
        }
        Ok(())
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
fn export(source: &mut Source, output: &Path, options: Options<'_>) -> io::Result<()> {
    use std::io::{Read, Write};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let cancelled = Arc::new(AtomicBool::new(false));
    if options.cancel_on_eof {
        let cancelled = Arc::clone(&cancelled);
        std::thread::spawn(move || {
            let _ = io::copy(&mut io::stdin().lock().take(1), &mut io::sink());
            cancelled.store(true, Ordering::Relaxed);
        });
    }
    let settings = gba::BuildSettings {
        backend: options.backend,
        compiler: options.compiler,
        title: options.title,
        subtitle: options.subtitle,
        play_label: options.play_label,
        palette: options.palette,
        art: options.art,
        language: Some(crate::lang::menu_tag(options.language)?),
    };
    let show_progress = options.progress;
    let report = gba::build(
        source,
        output,
        &settings,
        &cancelled,
        &move |percent, phase, detail| {
            if show_progress {
                let _ = writeln!(
                    io::stdout().lock(),
                    "gba-progress\t{percent}\t{phase}\t{detail}"
                );
            }
        },
    )?;
    super::write_json(io::stdout().lock(), &report)
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
fn export(_: &mut Source, _: &Path, _: Options<'_>) -> io::Result<()> {
    Err(io::Error::new(
        ErrorKind::Unsupported,
        "GBA executable export requires Windows x64",
    ))
}

fn argument() -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, USAGE)
}
