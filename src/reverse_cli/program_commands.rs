use std::ffi::OsString;
use std::io::{self, ErrorKind, Write};
use std::path::Path;

use holo_archiver::reverse::{self, ProgramArtifact, Source};

use super::{number, write_json};

const USAGE: &str = "\
  holo reverse program plan INPUT [--json] [options]
  holo reverse program ir INPUT [options]
  holo reverse program source INPUT [NEW_FILE.c] [options]
  holo reverse program llvm INPUT NEW_FILE.ll [--compiler CLANG] [options]
  holo reverse program build INPUT NEW_EXECUTABLE [--compiler CLANG_OR_CL] [options]
Program options: --address ADDRESS, --target-address ADDRESS (repeat for indirect destinations),
--map-elf (load a static ELF image), --entry ARCHIVE_PATH and --dict-dir CACHE.
Addresses accept decimal or hexadecimal with 0x.";

pub(super) fn run(args: &[OsString]) -> io::Result<()> {
    if args.is_empty() || matches!(args, [flag] if flag == "--help" || flag == "-h") {
        crate::lang::say!("{USAGE}");
        return Ok(());
    }
    let [command, input, rest @ ..] = args else {
        return Err(usage());
    };
    let command = crate::utf8(command)?;
    let (output, mut options) = match (command, rest) {
        ("build" | "llvm", [output, options @ ..])
            if !output.to_string_lossy().starts_with("--") =>
        {
            (Some(Path::new(output)), options)
        }
        ("source", [output, options @ ..]) if !output.to_string_lossy().starts_with("--") => {
            (Some(Path::new(output)), options)
        }
        ("plan" | "ir" | "source", _) => (None, rest),
        _ => return Err(usage()),
    };
    let mut address = None;
    let mut targets = Vec::new();
    let mut entry = None;
    let mut dictionary = None;
    let mut compiler = None;
    let mut json = false;
    let mut map_elf = false;
    while let Some((flag, next)) = options.split_first() {
        if flag == "--map-elf" && !map_elf {
            map_elf = true;
            options = next;
            continue;
        }
        if flag == "--json" && command == "plan" && !json {
            json = true;
            options = next;
            continue;
        }
        let [value, remaining @ ..] = next else {
            return Err(usage());
        };
        match crate::utf8(flag)? {
            "--address" if address.is_none() => address = Some(number(value)?),
            "--target-address" if targets.len() < 64 => targets.push(number(value)?),
            "--entry" if entry.is_none() => entry = Some(crate::utf8(value)?),
            "--dict-dir" if dictionary.is_none() => dictionary = Some(Path::new(value)),
            "--compiler" if compiler.is_none() && matches!(command, "build" | "llvm") => {
                compiler = Some(Path::new(value))
            }
            _ => return Err(usage()),
        }
        options = remaining;
    }
    if dictionary.is_some() && entry.is_none() {
        return Err(usage());
    }
    let mut source = Source::open(Path::new(input), entry, dictionary)?;
    let program = if map_elf {
        source.program_with_elf(address, &targets)?
    } else {
        source.program(address, &targets)?
    };
    let mut stdout = io::stdout().lock();
    match command {
        "plan" if json => write_json(stdout, &program.report()),
        "plan" => {
            let report = program.report();
            writeln!(
                stdout,
                "{} program at {:#x}",
                report.architecture, report.entry
            )?;
            writeln!(
                stdout,
                "{} instructions in {} blocks; {} function entries",
                report.instructions,
                report.blocks,
                report.functions.len()
            )?;
            writeln!(
                stdout,
                "{} direct calls, {} indirect calls, {} indirect jumps",
                report.direct_calls, report.indirect_calls, report.indirect_jumps
            )?;
            if report.mapped_segments != 0 {
                writeln!(
                    stdout,
                    "{} ELF memory segments, {} mapped bytes ({} initialized)",
                    report.mapped_segments, report.mapped_bytes, report.initialized_image_bytes
                )?;
            }
            for address in report.functions {
                writeln!(stdout, "  {address:#x}")?;
            }
            Ok(())
        }
        "ir" => write_json(stdout, &program),
        "source" => {
            let code = program.c_source();
            if let Some(output) = output {
                reverse::write_new(output, |file| file.write_all(code.as_bytes()))
            } else {
                stdout.write_all(code.as_bytes())
            }
        }
        "llvm" | "build" => {
            let artifact = if command == "llvm" {
                ProgramArtifact::LlvmIr
            } else {
                ProgramArtifact::Executable
            };
            reverse::compile_program(
                &program,
                output.expect("validated output"),
                compiler,
                artifact,
            )
        }
        _ => unreachable!("validated command"),
    }
}

fn usage() -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, USAGE)
}
