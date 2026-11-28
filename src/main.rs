use std::env;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::process::ExitCode;

use holo_archiver::archive::{Archive, HEADER, pack_path, write_recovered_bytes};
use holo_archiver::{MAX_ARCHIVE, unpack};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("holo: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> io::Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "--help" || flag == "-h" => {
            println!("{}", usage());
            Ok(())
        }
        [command, input, output] if command == "pack" => {
            let stats = pack_path(Path::new(input), Path::new(output))?;
            println!(
                "Original: {} B | Unique: {} B | Stored before protection: {} B | Archive: {} B",
                stats.original_bytes, stats.unique_bytes, stats.stored_bytes, stats.archive_bytes
            );
            Ok(())
        }
        [command, input] if command == "list" => {
            let archive = Archive::open(open_input(input)?)?;
            for entry in archive.entries() {
                match entry.size {
                    Some(bytes) => println!("file\t{bytes}\t{}", entry.path),
                    None => println!("dir\t-\t{}", entry.path),
                }
            }
            Ok(())
        }
        [command, input, output] if command == "unpack" => {
            let mut file = open_input(input)?;
            let mut header = [0; 6];
            let len = file.metadata()?.len();
            if len >= header.len() as u64 {
                file.read_exact(&mut header)?;
            }
            match Archive::open(&mut file) {
                Ok(mut archive) => archive.extract(Path::new(output)),
                Err(error) if header != HEADER && len <= MAX_ARCHIVE as u64 => {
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
            Archive::open(open_input(input)?)?.extract_file(name, Path::new(output))
        }
        _ => Err(io::Error::new(io::ErrorKind::InvalidInput, usage())),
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

fn usage() -> &'static str {
    "Usage:\n  holo pack INPUT OUTPUT.holo\n  holo list INPUT.holo\n  holo unpack INPUT.holo OUTPUT\n  holo extract INPUT.holo ENTRY OUTPUT"
}
