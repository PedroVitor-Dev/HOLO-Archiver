mod compat;
mod lang;
mod reverse_cli;

use std::env;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use holo_archiver::archive::{
    Archive, Container, Dictionary, Domain, GroupState, HEADER, PackOptions, Protection,
    add_snapshot, open_snapshot, pack_items_with_options, pack_path_with_options, patch_entry,
    replace_entry, write_recovered_bytes,
};
use holo_archiver::progress::{self, Progress};
use holo_archiver::{MAX_ARCHIVE, profile, unpack};
use lang::{notice, say};

fn main() -> ExitCode {
    let profiling = env::var_os("HOLO_PROFILE").is_some_and(|value| !value.is_empty());
    if profiling {
        profile::enable();
    }
    let reporting = env::var_os("HOLO_PROGRESS").is_some_and(|value| !value.is_empty());
    if reporting {
        progress::enable();
        start_progress_reports();
    }
    let started = Instant::now();
    let result = run();
    if reporting {
        report_progress();
    }
    if profiling {
        print_profile(started);
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("holo: {}", lang::tr(lang::Stream::Err, &error.to_string()));
            ExitCode::FAILURE
        }
    }
}

/// The last progress line written, so the reporter and the final report never repeat one.
static REPORTED: std::sync::Mutex<Progress> = std::sync::Mutex::new(Progress {
    done_bytes: 0,
    total_bytes: 0,
    done_files: 0,
    total_files: 0,
});

/// Report progress every 100 ms while the command runs, only when it changed.
fn start_progress_reports() {
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(100));
            report_progress();
        }
    });
}

/// Progress as tab-separated `progress`, done bytes, total bytes, done files and total files.
///
/// For HOLO archives the bytes are restored content. For other formats they are archive bytes
/// read, and the file total is unknown, so it is zero.
fn report_progress() {
    let mut reported = REPORTED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let current = progress::snapshot();
    if current == *reported {
        return;
    }
    *reported = current;
    let _ = writeln!(
        io::stderr().lock(),
        "progress	{}	{}	{}	{}",
        current.done_bytes,
        current.total_bytes,
        current.done_files,
        current.total_files
    );
}

/// Phase timers for benchmarks, as tab-separated `profile`, phase, calls and nanoseconds.
fn print_profile(started: Instant) {
    let mut stderr = io::stderr().lock();
    for total in profile::totals() {
        let _ = writeln!(
            stderr,
            "profile	{}	{}	{}",
            total.phase, total.calls, total.nanos
        );
    }
    let _ = writeln!(stderr, "profile	total	1	{}", started.elapsed().as_nanos());
}

fn run() -> io::Result<()> {
    let mut args: Vec<_> = env::args_os().skip(1).collect();
    let mut directory = None;
    if let [command, .., flag, path] = args.as_slice()
        && flag == "--dict-dir"
        && matches!(
            command.to_str(),
            Some(
                "list"
                    | "preview"
                    | "search"
                    | "index"
                    | "verify"
                    | "heal"
                    | "salvage"
                    | "unpack"
                    | "unpack-dir"
                    | "unpack-consume"
                    | "space"
                    | "extract"
                    | "mount"
                    | "replace-entry"
                    | "patch-entry"
                    | "snapshot"
            )
        )
    {
        directory = Some(PathBuf::from(path));
        args.truncate(args.len() - 2);
    }
    let directory = directory.as_deref();
    match args.as_slice() {
        [command, rest @ ..] if command == "compat" => compat::run(rest),
        [command, rest @ ..] if command == "reverse" => reverse_cli::run(rest),
        [command, rest @ ..] if command == "language" => lang::run(rest),
        [flag] if flag == "--help" || flag == "-h" => {
            say!(
                "{}\n{}\n{}\n{}",
                usage(),
                compat::USAGE,
                reverse_cli::USAGE,
                lang::USAGE
            );
            Ok(())
        }
        [flag] if flag == "--version" || flag == "-V" => {
            println!("holo {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        [command] if command == "studio-protocol" => {
            println!("3");
            Ok(())
        }
        [command, input, output, options @ ..] if command == "pack" => {
            run_pack(&[Path::new(input)], Path::new(output), options)
        }
        [command, output, rest @ ..] if command == "pack-items" => {
            let split = rest
                .iter()
                .position(|arg| arg.to_str().is_some_and(|arg| arg.starts_with("--")))
                .unwrap_or(rest.len());
            let (items, options) = rest.split_at(split);
            if items.len() < 2 {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, usage()));
            }
            let items: Vec<_> = items.iter().map(Path::new).collect();
            run_pack(&items, Path::new(output), options)
        }
        [command, operation, raw, output, domain, license, origin]
            if command == "dict" && operation == "create" =>
        {
            let domain = Domain::parse(utf8(domain)?)?;
            let dict = Dictionary::create(
                Path::new(raw),
                Path::new(output),
                domain,
                utf8(license)?,
                utf8(origin)?,
            )?;
            print_dictionary(&dict);
            Ok(())
        }
        [command, operation, package, cache] if command == "dict" && operation == "import" => {
            let path = Dictionary::open(Path::new(package))?.import(Path::new(cache))?;
            println!("{}", path.display());
            Ok(())
        }
        [command, operation, package] if command == "dict" && operation == "inspect" => {
            print_dictionary(&Dictionary::open(Path::new(package))?);
            Ok(())
        }
        [command, operation, input, rest @ ..] if command == "snapshot" => {
            match (operation.to_str(), rest) {
                (Some("add"), [folder]) => {
                    let result = add_snapshot(Path::new(input), Path::new(folder), directory)?;
                    println!("snapshot\t{}\t{}", result.id, result.appended_bytes);
                    Ok(())
                }
                (Some("list"), []) => {
                    let archive = Archive::open_with_dictionary_dir(open_input(input)?, directory)?;
                    let mut out = io::stdout().lock();
                    for (index, snapshot) in archive.snapshots().iter().enumerate() {
                        let date = snapshot
                            .timestamp
                            .map_or_else(|| "-".to_owned(), |date| date.to_string());
                        writeln!(out, "snapshot\t{}\t{date}", index + 1)?;
                    }
                    Ok(())
                }
                (Some("restore"), [id, destination]) => open_snapshot(
                    Path::new(input),
                    utf8(id)?.parse().map_err(io::Error::other)?,
                    directory,
                )?
                .extract_directory(Path::new(destination)),
                (Some("verify"), [id]) => {
                    let archive = open_snapshot(
                        Path::new(input),
                        utf8(id)?.parse().map_err(io::Error::other)?,
                        directory,
                    )?;
                    verify_archive(archive)
                }
                _ => Err(io::Error::new(io::ErrorKind::InvalidInput, usage())),
            }
        }
        [command, archive, entry, offset, source] if command == "patch-entry" => {
            let offset = utf8(offset)?.parse().map_err(io::Error::other)?;
            patch_entry(
                Path::new(archive),
                utf8(entry)?,
                offset,
                Path::new(source),
                directory,
            )
        }
        [command, archive, entry, source] if command == "replace-entry" => replace_entry(
            Path::new(archive),
            utf8(entry)?,
            Path::new(source),
            directory,
        ),
        [command, input, rest @ ..] if command == "mount" => {
            let (mountpoint, writable) = match rest {
                [] => (None, false),
                [flag] if flag == "--write" => (None, true),
                [path] => (Some(utf8(path)?), false),
                [path, flag] if flag == "--write" => (Some(utf8(path)?), true),
                [flag, path] if flag == "--write" => (Some(utf8(path)?), true),
                _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, usage())),
            };
            holo_archiver::mount::mount_with_options(
                Path::new(input),
                mountpoint,
                directory,
                writable,
            )
        }
        [command, input] if command == "list" => {
            let mut archive = Archive::open_with_dictionary_dir(open_input(input)?, directory)?;
            print_dependency(&mut archive);
            for entry in archive.entries() {
                match entry.size {
                    Some(bytes) => println!("file\t{bytes}\t{}", entry.path),
                    None => println!("dir\t-\t{}", entry.path),
                }
            }
            Ok(())
        }
        [command, input, flag] if command == "list" && flag == "--long" => {
            let file = open_input(input)?;
            let bytes = file.metadata()?.len();
            let mut archive = Archive::open_with_dictionary_dir(file, directory)?;
            let mut stdout = io::stdout().lock();
            let history = if archive.snapshots().is_empty() {
                String::new()
            } else {
                format!("\tsnapshots={}", archive.snapshots().len())
            };
            writeln!(
                stdout,
                "archive\tformat=0.{}\tsource={}\tindex={}\tbytes={bytes}\tprotection={}{history}",
                archive.format_version(),
                if archive.is_folder() {
                    "folder"
                } else {
                    "file"
                },
                if archive.has_semantic_index() {
                    "yes"
                } else {
                    "no"
                },
                archive.protection().map_or("custom", Protection::name),
            )?;
            drop(stdout);
            print_dependency(&mut archive);
            let mut stdout = io::stdout().lock();
            for entry in archive.entries() {
                match (entry.size, entry.stored, entry.hash) {
                    (Some(size), Some(stored), hash) => {
                        let hash = hash.unwrap_or("-");
                        writeln!(stdout, "file\t{size}\t{stored}\t{hash}\t{}", entry.path)?
                    }
                    _ => writeln!(stdout, "dir\t-\t-\t-\t{}", entry.path)?,
                }
            }
            Ok(())
        }
        [command, input, entry, offset, length] if command == "preview" => {
            let offset = utf8(offset)?.parse().map_err(io::Error::other)?;
            let length: usize = utf8(length)?.parse().map_err(io::Error::other)?;
            if length > 65_536 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "preview length must be at most 65536 bytes",
                ));
            }
            let mut archive = Archive::open_with_dictionary_dir(open_input(input)?, directory)?;
            let mut bytes = vec![0; length];
            let count = archive.read_range(utf8(entry)?, offset, &mut bytes)?;
            let text = String::from_utf8_lossy(&bytes[..count]);
            let mut stdout = io::stdout().lock();
            for ch in text.chars() {
                match ch {
                    '\n' | '\r' | '\t' => write!(stdout, "{ch}")?,
                    ch if ch.is_control() => write!(stdout, "{}", ch.escape_default())?,
                    ch => write!(stdout, "{ch}")?,
                }
            }
            Ok(())
        }
        [command, input, output] if command == "index" => {
            let mut archive = Archive::open_with_dictionary_dir(open_input(input)?, directory)?;
            let count = archive.write_semantic_index(Path::new(output))?;
            say!("Indexed {count} passages.");
            Ok(())
        }
        [command, input, query, flag] if command == "search" && flag == "--semantic" => {
            let mut archive = Archive::open_with_dictionary_dir(open_input(input)?, directory)?;
            let query = utf8(query)?;
            if let Some(hits) = archive.search_semantic(query)?
                && !hits.is_empty()
            {
                let mut stdout = io::stdout().lock();
                for hit in hits {
                    writeln!(
                        stdout,
                        "{}\t{}\t{:.6}\t{}",
                        hit.offset, hit.length, hit.score, hit.path
                    )?;
                }
                return Ok(());
            }
            notice!("no semantic results; using exact search");
            print_exact_search(&mut archive, query)
        }
        [command, input, query] if command == "search" => {
            let mut archive = Archive::open_with_dictionary_dir(open_input(input)?, directory)?;
            print_exact_search(&mut archive, utf8(query)?)
        }
        [command, input] if command == "verify" => verify_archive(
            Archive::open_with_dictionary_dir(open_input(input)?, directory)?,
        ),
        [command, input, output] if command == "heal" => {
            Archive::open_with_dictionary_dir(open_input(input)?, directory)?
                .heal(Path::new(output))?;
            say!("Healed archive passed full verification.");
            Ok(())
        }
        [command, input, output] if command == "salvage" => {
            let report = Archive::open_with_dictionary_dir(open_input(input)?, directory)?
                .salvage(Path::new(output))?;
            say!(
                "Exported {} verified files; {} missing.",
                report.exported,
                report.missing.len()
            );
            for file in report.missing {
                println!(
                    "missing\t{}\t{:?}\t{}",
                    file.path,
                    file.missing_chunks,
                    file.error.as_deref().unwrap_or("")
                );
            }
            Ok(())
        }
        [command, input, output, flags @ ..]
            if command == "unpack-consume"
                && flags.iter().all(|flag| flag == "--discard-snapshots") =>
        {
            holo_archiver::archive::unpack_consuming(
                Path::new(input),
                Path::new(output),
                &holo_archiver::archive::ConsumeOptions {
                    dictionaries: directory,
                    discard_snapshots: !flags.is_empty(),
                },
            )
        }
        [command, input] if command == "unpack-consume" => {
            let destination = holo_archiver::archive::pending_destination(Path::new(input))?
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::NotFound,
                        "no interrupted extraction of this archive; give a new folder to extract into",
                    )
                })?;
            println!("{}", destination.display());
            holo_archiver::archive::unpack_consuming(
                Path::new(input),
                &destination,
                &holo_archiver::archive::ConsumeOptions {
                    dictionaries: directory,
                    discard_snapshots: false,
                },
            )
        }
        [command, input, output] if command == "space" => {
            let space =
                holo_archiver::archive::space(Path::new(input), Path::new(output), directory)?;
            let free = space.free.map_or("-".to_string(), |free| free.to_string());
            let yes_no = |value: bool| if value { "yes" } else { "no" };
            println!("output\t{}", space.output);
            println!("archive\t{}", space.archive);
            println!("keep\t{}", space.keep);
            println!("consume\t{}", space.consume);
            println!("reserve\t{}", holo_archiver::archive::CONSUME_RESERVE);
            println!("free\t{free}");
            println!("holes\t{}", yes_no(space.holes));
            println!("same-volume\t{}", yes_no(space.same_volume));
            Ok(())
        }
        [command, input, output] if command == "unpack-dir" => {
            Archive::open_with_dictionary_dir(open_input(input)?, directory)?
                .extract_directory(Path::new(output))
        }
        [command, input, output] if command == "unpack" => {
            let mut file = open_input(input)?;
            let mut header = [0; 6];
            let len = file.metadata()?.len();
            if len >= header.len() as u64 {
                file.read_exact(&mut header)?;
            }
            match Archive::open_with_dictionary_dir(&mut file, directory) {
                Ok(mut archive) => archive.extract(Path::new(output)),
                Err(error) if header != *HEADER && len <= MAX_ARCHIVE as u64 => {
                    file.seek(SeekFrom::Start(0))?;
                    let mut bytes = Vec::new();
                    (&mut file)
                        .take((MAX_ARCHIVE + 1) as u64)
                        .read_to_end(&mut bytes)?;
                    let recovered = unpack(&bytes).map_err(|legacy_error| {
                        if header == *b"HOLO\x00\x01" {
                            legacy_error
                        } else {
                            error
                        }
                    })?;
                    write_recovered_bytes(Path::new(output), &recovered)
                }
                Err(error) => Err(error),
            }
        }
        [command, input, entry, output] if command == "extract" => {
            let name = entry.to_str().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "archive path must be UTF-8")
            })?;
            Archive::open_with_dictionary_dir(open_input(input)?, directory)?
                .extract_file(name, Path::new(output))
        }
        _ => Err(io::Error::new(io::ErrorKind::InvalidInput, usage())),
    }
}

fn utf8(value: &OsStr) -> io::Result<&str> {
    value.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "dictionary metadata must be UTF-8",
        )
    })
}

fn verify_archive(mut archive: Archive<File>) -> io::Result<()> {
    print_dependency(&mut archive);
    let report = archive.verify()?;
    println!(
        "header\t{}",
        if report.header_intact {
            "intact"
        } else {
            "damaged"
        }
    );
    for group in &report.groups {
        let health = group.health;
        println!(
            "group\t{}\t{:?}\tvalid={}/{}\tmissing={}\tduplicates={}\t{}",
            group.name,
            health.state,
            health.valid,
            health.expected,
            health.missing(),
            health.duplicates,
            group.error.as_deref().unwrap_or(""),
        );
    }
    for file in &report.files {
        println!(
            "file\t{:?}\t{}\t{:?}\t{}",
            file.state,
            file.path,
            file.missing_chunks,
            file.error.as_deref().unwrap_or("")
        );
    }
    let state = report.state();
    println!("archive\t{state:?}");
    if state == GroupState::Missing {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "archive contains missing data",
        ));
    }
    Ok(())
}

fn run_pack(inputs: &[&Path], output: &Path, mut options: &[std::ffi::OsString]) -> io::Result<()> {
    let mut dictionary = None;
    let mut structured = None;
    let mut format = None;
    let mut protection = None;
    while !options.is_empty() {
        match options {
            [flag, rest @ ..]
                if matches!(flag.to_str(), Some("--structured" | "--no-structured"))
                    && structured.is_none() =>
            {
                structured = Some(flag == "--structured");
                options = rest;
            }
            [flag, path, rest @ ..] if flag == "--dict" && dictionary.is_none() => {
                dictionary = Some(Dictionary::open(Path::new(path))?);
                options = rest;
            }
            [flag, value, rest @ ..]
                if flag == "--format"
                    && format.is_none()
                    && matches!(value.to_str(), Some("0.5" | "0.7" | "0.8")) =>
            {
                format = value.to_str().map(str::to_owned);
                options = rest;
            }
            [flag, value, rest @ ..] if flag == "--protection" && protection.is_none() => {
                protection = Some(Protection::parse(utf8(value)?)?);
                options = rest;
            }
            _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, usage())),
        }
    }
    let container = match format.as_deref() {
        Some("0.5") if protection.is_some() => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "format 0.5 has a fixed protection level; omit --protection",
            ));
        }
        Some("0.5") => Container::V05,
        Some("0.7") if protection == Some(Protection::Chameleon) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "chameleon protection requires format 0.8",
            ));
        }
        Some("0.8") => Container::V08(protection.unwrap_or_default()),
        None if protection == Some(Protection::Chameleon) => Container::V08(Protection::Chameleon),
        _ => Container::V07(protection.unwrap_or_default()),
    };
    let options = PackOptions {
        dictionary: dictionary.as_ref(),
        structured: structured.unwrap_or(true),
        container,
    };
    let stats = match inputs {
        [input] => pack_path_with_options(input, output, options)?,
        _ => pack_items_with_options(inputs, output, options)?,
    };
    say!(
        "Original: {} B | Unique: {} B | Stored before protection: {} B | Archive: {} B",
        stats.original_bytes,
        stats.unique_bytes,
        stats.stored_bytes,
        stats.archive_bytes
    );
    let counts = stats.routing;
    println!(
        "Blocks: raw={} zstd={} dictionary={} arithmetic={}/{} trials columnar={}/{} trials drift={} delta={} | bypass: signature={} entropy={}",
        counts.raw,
        counts.zstd,
        counts.dictionary,
        counts.arithmetic,
        counts.arithmetic_trials,
        counts.columnar,
        counts.columnar_trials,
        counts.columnar_drift,
        stats.delta,
        counts.packed_bypass,
        counts.entropy_bypass
    );
    if counts.dictionary > 0
        && let Some(dict) = dictionary
    {
        say!(
            "Required dictionary: {} ({} B package)",
            dict.digest().to_hex(),
            dict.package_size()
        );
    }
    Ok(())
}

fn print_dictionary(dict: &Dictionary) {
    println!("BLAKE3: {}", dict.digest().to_hex());
    say!("Architecture: zstd-dict-v1");
    say!("Domain: {}", dict.domain().name());
    say!("License: {}", dict.license());
    say!("Origin: {}", dict.origin());
    say!("Payload: {} B", dict.bytes().len());
    say!("Package: {} B", dict.package_size());
}

fn print_dependency(archive: &mut Archive<File>) {
    if let Some(digest) = archive.dictionary_digest().map(str::to_owned) {
        let status = match archive.check_dictionary() {
            Ok(()) => "available".into(),
            Err(error) => error.to_string(),
        };
        println!("dictionary\t{digest}\t{status}");
    }
}

fn open_input(path: &OsStr) -> io::Result<File> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "input must be a regular file",
        ));
    }
    Ok(file)
}

fn print_exact_search(archive: &mut Archive<File>, query: &str) -> io::Result<()> {
    let report = archive.search_text(query, 64 * 1024 * 1024, 100)?;
    let mut stdout = io::stdout().lock();
    for hit in report.hits {
        writeln!(stdout, "{}\t{}", hit.offset, hit.path)?;
    }
    if report.truncated {
        notice!("partial search after {} bytes", report.scanned_bytes);
    }
    Ok(())
}

fn usage() -> &'static str {
    "Usage:\n  holo pack INPUT OUTPUT.holo [--dict PACKAGE.hdict] [--structured | --no-structured] [--format 0.8 | 0.7 | 0.5] [--protection normal | high | none | chameleon]\n  holo pack-items OUTPUT.holo ITEM ITEM... [pack options]\n  holo list INPUT.holo [--long]\n  holo preview INPUT.holo ENTRY OFFSET LENGTH\n  holo index INPUT.holo OUTPUT.holo\n  holo search INPUT.holo QUERY [--semantic]\n  holo unpack INPUT.holo OUTPUT\n  holo unpack-dir INPUT.holo NEW_DIRECTORY\n  holo unpack-consume INPUT.holo [NEW_DIRECTORY] [--discard-snapshots]\n  holo space INPUT.holo NEW_DIRECTORY\n  holo extract INPUT.holo ENTRY OUTPUT\n  holo verify INPUT.holo\n  holo heal INPUT.holo OUTPUT.holo\n  holo salvage INPUT.holo OUTPUT_DIR\n  holo mount INPUT.holo [DRIVE_OR_DIRECTORY] [--write]\n  holo snapshot add ARCHIVE.holo FOLDER\n  holo snapshot list ARCHIVE.holo\n  holo snapshot restore ARCHIVE.holo ID NEW_DIRECTORY\n  holo snapshot verify ARCHIVE.holo ID\n  holo replace-entry ARCHIVE.holo ENTRY REPLACEMENT_FILE\n  holo patch-entry ARCHIVE.holo ENTRY OFFSET PATCH_FILE\n  holo dict create RAW PACKAGE.hdict DOMAIN LICENSE ORIGIN\n  holo dict inspect PACKAGE.hdict\n  holo dict import PACKAGE.hdict CACHE\n  holo language [list | set LANGUAGE | auto]\n  holo --version\nArchive readers accept --dict-dir CACHE."
}
