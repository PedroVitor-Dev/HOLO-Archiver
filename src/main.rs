use std::env;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::process::ExitCode;

use holo_archiver::{MAX_ARCHIVE, MAX_INPUT, pack, unpack};

type Transform = fn(&[u8]) -> io::Result<Vec<u8>>;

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
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h") {
        println!("{}", usage());
        return Ok(());
    }
    let [command, input, output] = args.as_slice() else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, usage()));
    };
    let (limit, transform): (usize, Transform) = match command.to_str() {
        Some("pack") => (MAX_INPUT, pack),
        Some("unpack") => (MAX_ARCHIVE, unpack),
        _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, usage())),
    };
    let mut bytes = Vec::new();
    let input = File::open(input)?;
    if !input.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "input must be a regular file",
        ));
    }
    input.take((limit + 1) as u64).read_to_end(&mut bytes)?;
    let result = transform(&bytes)?;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?
        .write_all(&result)
}

fn usage() -> &'static str {
    "Usage: holo pack INPUT OUTPUT.holo | holo unpack INPUT.holo OUTPUT"
}
