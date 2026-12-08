mod gba_commands;
mod n64_commands;
mod program_commands;

use std::ffi::OsString;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use holo_archiver::reverse::{self, Source};

pub const USAGE: &str = "\
  holo reverse inspect INPUT [--json]
  holo reverse hex INPUT [--offset OFFSET] [--length LENGTH]
  holo reverse strings INPUT [--offset OFFSET] [--json]
  holo reverse extract-region INPUT INDEX NEW_FILE
  holo reverse disassemble INPUT --address ADDRESS
  holo reverse decompile INPUT [NEW_FILE.c] --address ADDRESS
  holo reverse recompile INPUT NEW_OBJECT --address ADDRESS [--compiler CLANG_OR_CL]
  holo reverse program plan|ir|source|llvm|build INPUT ... (see reverse program --help)
  holo reverse gba inspect|build INPUT ... (see reverse gba --help)
  holo reverse n64 inspect|build|static INPUT ... (see reverse n64 --help)
Reverse commands accept --entry ARCHIVE_PATH and --dict-dir CACHE for an entry in a .holo.
Offsets and addresses accept decimal or hexadecimal with 0x.";

pub fn run(args: &[OsString]) -> io::Result<()> {
    if let [group, rest @ ..] = args
        && group == "gba"
    {
        return gba_commands::run(rest);
    }
    if let [group, rest @ ..] = args
        && group == "program"
    {
        return program_commands::run(rest);
    }
    if let [group, rest @ ..] = args
        && group == "n64"
    {
        return n64_commands::run(rest);
    }
    if args.is_empty() || matches!(args, [flag] if flag == "--help" || flag == "-h") {
        crate::lang::say!("{USAGE}");
        return Ok(());
    }
    let [verb, input, tail @ ..] = args else {
        return Err(usage());
    };
    let verb = super::utf8(verb)?;
    let mut tail = tail;
    let mut output = None;
    let mut index = 0;
    match verb {
        "extract-region" => {
            let [region, path, rest @ ..] = tail else {
                return Err(usage());
            };
            index = usize::try_from(number(region)?).map_err(|_| usage())?;
            output = Some(Path::new(path));
            tail = rest;
        }
        "recompile" => {
            let [path, rest @ ..] = tail else {
                return Err(usage());
            };
            output = Some(Path::new(path));
            tail = rest;
        }
        "decompile" if matches!(tail, [path, ..] if !path.to_string_lossy().starts_with("--")) => {
            output = Some(Path::new(&tail[0]));
            tail = &tail[1..];
        }
        "inspect" | "hex" | "strings" | "disassemble" | "decompile" => {}
        _ => return Err(usage()),
    }
    if output.is_some_and(|path| path.to_string_lossy().starts_with("--")) {
        return Err(usage());
    }

    let mut entry = None;
    let mut dictionary = None;
    let mut compiler = None;
    let mut json = false;
    let mut offset = None;
    let mut length = None;
    let mut address = None;
    while let Some((flag, rest)) = tail.split_first() {
        if flag == "--json" && !json && matches!(verb, "inspect" | "strings") {
            json = true;
            tail = rest;
            continue;
        }
        let [value, rest @ ..] = rest else {
            return Err(usage());
        };
        match super::utf8(flag)? {
            "--entry" if entry.is_none() => entry = Some(super::utf8(value)?),
            "--dict-dir" if dictionary.is_none() => dictionary = Some(PathBuf::from(value)),
            "--compiler" if compiler.is_none() && verb == "recompile" => {
                compiler = Some(Path::new(value))
            }
            "--offset" if offset.is_none() && matches!(verb, "hex" | "strings") => {
                offset = Some(number(value)?)
            }
            "--length" if length.is_none() && verb == "hex" => length = Some(number(value)?),
            "--address"
                if address.is_none()
                    && matches!(verb, "disassemble" | "decompile" | "recompile") =>
            {
                address = Some(number(value)?);
            }
            _ => return Err(usage()),
        }
        tail = rest;
    }
    if dictionary.is_some() && entry.is_none() {
        return Err(usage());
    }
    let mut source = Source::open(Path::new(input), entry, dictionary.as_deref())?;
    let offset = offset.unwrap_or(0);
    let mut stdout = io::stdout().lock();
    match verb {
        "inspect" => {
            let report = source.inspect()?;
            if json {
                write_json(stdout, &report)?;
            } else {
                writeln!(
                    stdout,
                    "{} — {} ({})",
                    report.name, report.format, report.confidence
                )?;
                writeln!(
                    stdout,
                    "{} bytes, sample entropy {:.3} bits/byte over {} bytes",
                    report.size, report.sample_entropy, report.sample_bytes
                )?;
                if let Some(arch) = report.architecture {
                    writeln!(
                        stdout,
                        "architecture: {arch} ({})",
                        report.endian.unwrap_or("?")
                    )?;
                }
                if let Some(entry) = report.entry_address {
                    writeln!(stdout, "entry address: {entry:#x}")?;
                }
                for evidence in &report.evidence {
                    writeln!(stdout, "{evidence}")?;
                }
                for (index, region) in report.regions.iter().enumerate() {
                    writeln!(
                        stdout,
                        "[{index}] {} offset={} stored={} size={} address={}{}{}",
                        region.name,
                        hex_option(region.offset),
                        region.stored_size,
                        region.size,
                        hex_option(region.address),
                        if region.executable { " executable" } else { "" },
                        if region.compressed { " compressed" } else { "" }
                    )?;
                }
            }
        }
        "hex" => {
            let length = usize::try_from(length.unwrap_or(1024)).map_err(|_| usage())?;
            write!(stdout, "{}", source.hex(offset, length)?)?;
        }
        "strings" => {
            let page = source.strings(offset)?;
            if json {
                write_json(stdout, &page)?;
            } else {
                for found in page.found {
                    let note = if found.text.len() < found.length {
                        " …"
                    } else {
                        ""
                    };
                    writeln!(stdout, "{:016x}  {}{note}", found.offset, found.text)?;
                }
                if page.truncated {
                    writeln!(stdout, "… display limit reached for this page")?;
                }
                if let Some(next) = page.next_offset {
                    writeln!(stdout, "next page: --offset {next:#x}")?;
                }
            }
        }
        "extract-region" => source.extract_region(index, output.expect("validated output"))?,
        "disassemble" | "decompile" | "recompile" => {
            let address = address.ok_or_else(|| {
                io::Error::new(
                    ErrorKind::InvalidInput,
                    "--address requires a routine address",
                )
            })?;
            let routine = source.routine(address)?;
            match verb {
                "disassemble" => write!(stdout, "{}", routine.assembly())?,
                "decompile" => {
                    let text = routine.c_source()?;
                    if let Some(path) = output {
                        reverse::write_new(path, |file| file.write_all(text.as_bytes()))?;
                    } else {
                        write!(stdout, "{text}")?;
                    }
                }
                _ => reverse::compile(&routine, output.expect("validated output"), compiler)?,
            }
        }
        _ => unreachable!("validated verb"),
    }
    Ok(())
}

fn write_json(mut output: impl Write, value: &impl serde::Serialize) -> io::Result<()> {
    serde_json::to_writer_pretty(&mut output, value)?;
    writeln!(output)
}

fn hex_option(value: Option<u64>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| format!("{value:#x}"))
}

fn number(value: &std::ffi::OsStr) -> io::Result<u64> {
    let value = super::utf8(value)?;
    let parsed = if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16)
    } else {
        value.parse()
    };
    parsed.map_err(|_| {
        io::Error::new(
            ErrorKind::InvalidInput,
            "expected a decimal or hexadecimal number",
        )
    })
}

fn usage() -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, USAGE)
}
