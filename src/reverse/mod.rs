//! Bounded static inspection and recompilation for selected game code.

mod compiler;
mod formats;
pub mod gba;
mod lift;
pub mod n64;
mod program;

use std::fs::File;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;

use serde::Serialize;

use crate::archive::{Archive, RandomReader};

pub use compiler::{ProgramArtifact, compile, compile_program};
pub use lift::Routine;
pub use program::{Program, ProgramReport};

const SAMPLE_BYTES: usize = 64 * 1024;
pub const HEX_BYTES: usize = 4 * 1024;

enum Input {
    File(File),
    Entry(Box<RandomReader<File>>, usize),
}

/// An open regular file or a single, verified-by-chunk archive entry.
pub struct Source {
    input: Input,
    len: u64,
    name: String,
    ps3_folder: bool,
}

impl Source {
    pub fn open(path: &Path, entry: Option<&str>, dictionary: Option<&Path>) -> io::Result<Self> {
        let metadata = path.metadata()?;
        if let Some(entry) = entry {
            if !metadata.is_file() {
                return Err(argument("--entry requires a regular .holo file"));
            }
            let archive = Archive::open_with_dictionary_dir(File::open(path)?, dictionary)?;
            let reader = RandomReader::new(archive);
            let (index, len) = reader
                .entries()
                .enumerate()
                .find_map(|(index, info)| (info.path == entry).then_some((index, info.size)))
                .and_then(|(index, size)| size.map(|size| (index, size)))
                .ok_or_else(|| {
                    io::Error::new(ErrorKind::NotFound, "no file with that archive path")
                })?;
            return Ok(Self {
                input: Input::Entry(Box::new(reader), index),
                len,
                name: entry.to_owned(),
                ps3_folder: false,
            });
        }

        let eboot;
        let file = if metadata.is_dir() {
            let root = path.canonicalize()?;
            eboot = ["PS3_GAME/USRDIR/EBOOT.BIN", "USRDIR/EBOOT.BIN"]
                .into_iter()
                .find_map(|candidate| root.join(candidate).canonicalize().ok())
                .filter(|candidate| candidate.starts_with(&root))
                .ok_or_else(|| {
                    argument("folder is missing an accessible PS3_GAME/USRDIR/EBOOT.BIN")
                })?;
            eboot.as_path()
        } else {
            path
        };
        if !file.metadata()?.is_file() {
            return Err(argument("analysis requires a regular file"));
        }
        let opened = File::open(file)?;
        Ok(Self {
            len: opened.metadata()?.len(),
            input: Input::File(opened),
            name: file.to_string_lossy().into_owned(),
            ps3_folder: metadata.is_dir(),
        })
    }

    fn check(&self, offset: u64, len: u64) -> io::Result<()> {
        if offset > self.len || len > self.len - offset {
            return Err(invalid("binary range extends beyond the input"));
        }
        Ok(())
    }

    fn read(&mut self, offset: u64, output: &mut [u8]) -> io::Result<()> {
        self.check(offset, output.len() as u64)?;
        match &mut self.input {
            Input::File(file) => {
                file.seek(SeekFrom::Start(offset))?;
                file.read_exact(output)?;
            }
            Input::Entry(reader, index) => {
                if reader.read(*index, offset, output)? != output.len() {
                    return Err(io::Error::new(
                        ErrorKind::UnexpectedEof,
                        "truncated archive entry",
                    ));
                }
            }
        }
        Ok(())
    }

    fn bytes(&mut self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        self.check(offset, len as u64)?;
        let mut bytes = vec![0; len];
        self.read(offset, &mut bytes)?;
        Ok(bytes)
    }

    fn page(&mut self, offset: u64, max: usize) -> io::Result<Vec<u8>> {
        self.check(offset, 0)?;
        self.bytes(offset, (self.len - offset).min(max as u64) as usize)
    }

    pub fn inspect(&mut self) -> io::Result<Report> {
        let sample = self.page(0, SAMPLE_BYTES)?;
        let mut report = Report {
            name: visible(&self.name),
            size: self.len,
            format: "unknown",
            confidence: "unknown",
            architecture: None,
            endian: None,
            entry_address: None,
            regions: Vec::new(),
            evidence: Vec::new(),
            sample_bytes: sample.len(),
            sample_entropy: entropy(&sample),
            can_translate: false,
            can_map_elf: false,
            code: Vec::new(),
            elf_loads: Vec::new(),
        };
        formats::identify(self, &sample, &mut report)?;
        if self.ps3_folder {
            report
                .evidence
                .push("PS3 disc layout (USRDIR/EBOOT.BIN)".to_owned());
        }
        report.can_translate = !report.code.is_empty();
        report.can_map_elf = report.can_translate && !report.elf_loads.is_empty();
        Ok(report)
    }

    pub fn hex(&mut self, offset: u64, len: usize) -> io::Result<String> {
        if !(1..=HEX_BYTES).contains(&len) {
            return Err(argument("hex length must be between 1 and 4096 bytes"));
        }
        let bytes = self.page(offset, len)?;
        let mut text = String::new();
        for (index, row) in bytes.chunks(16).enumerate() {
            use std::fmt::Write as _;
            write!(text, "{:016x}  ", offset + (index * 16) as u64).unwrap();
            for byte in row {
                write!(text, "{byte:02x} ").unwrap();
            }
            for _ in row.len()..16 {
                text.push_str("   ");
            }
            text.push_str(" |");
            for &byte in row {
                text.push(if printable(byte) { byte as char } else { '.' });
            }
            text.push_str("|\n");
        }
        Ok(text)
    }

    /// Strings with four or more printable ASCII characters in one bounded page.
    pub fn strings(&mut self, offset: u64) -> io::Result<StringPage> {
        let bytes = self.page(offset, SAMPLE_BYTES)?;
        let mut found = Vec::new();
        let mut truncated = false;
        let mut position = 0;
        for run in bytes.split(|&byte| !printable(byte)) {
            if run.len() >= 4 {
                if found.len() == 256 {
                    truncated = true;
                    break;
                }
                let end = run.len().min(256);
                let text = std::str::from_utf8(&run[..end]).expect("printable ASCII");
                found.push(FoundString {
                    offset: offset + position as u64,
                    text: text.to_owned(),
                    length: run.len(),
                });
            }
            position += run.len() + 1;
        }
        Ok(StringPage {
            next_offset: (offset + (bytes.len() as u64) < self.len)
                .then_some(offset + bytes.len() as u64),
            truncated,
            found,
        })
    }

    pub fn routine(&mut self, address: u64) -> io::Result<Routine> {
        if !address.is_multiple_of(4) {
            return Err(argument("routine address must be aligned to 4 bytes"));
        }
        let report = self.inspect()?;
        let (span, delta) = report.code_location(address)?;
        let byte_count = (span.len - delta).min(lift::MAX_BYTES as u64) as usize;
        let bytes = self.bytes(span.offset + delta, byte_count)?;
        Ok(Routine::decode(span.isa, address, &bytes))
    }

    /// Follow statically reachable code in this executable image.
    pub fn program(&mut self, start: Option<u64>, targets: &[u64]) -> io::Result<Program> {
        self.discover_program(start, targets, false)
    }

    /// Recompile with the initialization bytes and access permissions of a static ELF.
    pub fn program_with_elf(&mut self, start: Option<u64>, targets: &[u64]) -> io::Result<Program> {
        self.discover_program(start, targets, true)
    }

    fn discover_program(
        &mut self,
        start: Option<u64>,
        targets: &[u64],
        map_elf: bool,
    ) -> io::Result<Program> {
        use std::collections::btree_map::Entry;
        const PAGE: u64 = 4096;

        let report = self.inspect()?;
        let start = start
            .or(report.entry_address)
            .ok_or_else(|| argument("this input needs an explicit executable --address"))?;
        let (entry, _) = report.code_location(start)?;
        let architecture = entry.isa;
        let stack_end = program::STACK_BASE + program::STACK_LEN;
        if report.regions.iter().any(|region| {
            region.address.is_some_and(|address| {
                region.size != 0
                    && address < stack_end
                    && program::STACK_BASE < address.saturating_add(region.size)
            })
        }) {
            return Err(unsupported("image region overlaps the guest stack"));
        }
        let image = if map_elf {
            program::MemoryImage::read(self, &report.elf_loads)?
        } else {
            program::MemoryImage::default()
        };
        let mut pages = std::collections::BTreeMap::new();
        Program::discover(start, targets, architecture, image, |address| {
            let (span, delta) = report.code_location(address).map_err(|err| {
                invalid(format!(
                    "cannot follow executable address {address:#x}: {err}"
                ))
            })?;
            if span.isa != architecture || span.len - delta < 4 {
                return Err(invalid(format!(
                    "invalid instruction range at {address:#x}"
                )));
            }
            let page = delta / PAGE * PAGE;
            let index = (delta - page) as usize;
            let bytes = match pages.entry((span.address, page)) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(
                    self.bytes(span.offset + page, (span.len - page).min(PAGE + 3) as usize)?,
                ),
            };
            let word = bytes[index..index + 4]
                .try_into()
                .expect("checked instruction range");
            Ok(match architecture {
                lift::Isa::Aarch64 => u32::from_le_bytes(word),
                lift::Isa::PowerPc => u32::from_be_bytes(word),
            })
        })
    }

    pub fn extract_region(&mut self, index: usize, destination: &Path) -> io::Result<()> {
        let report = self.inspect()?;
        let region = report
            .regions
            .get(index)
            .ok_or_else(|| argument("region index is outside the inspection report"))?;
        let mut offset = region
            .offset
            .ok_or_else(|| argument("region has no stored bytes"))?;
        let mut remaining = region.stored_size;
        write_new(destination, |output| {
            let mut buffer = vec![0; SAMPLE_BYTES];
            while remaining != 0 {
                let take = remaining.min(buffer.len() as u64) as usize;
                self.read(offset, &mut buffer[..take])?;
                output.write_all(&buffer[..take])?;
                offset += take as u64;
                remaining -= take as u64;
            }
            Ok(())
        })
    }
}

#[derive(Serialize)]
pub struct Report {
    pub name: String,
    pub size: u64,
    pub format: &'static str,
    pub confidence: &'static str,
    pub architecture: Option<&'static str>,
    pub endian: Option<&'static str>,
    pub entry_address: Option<u64>,
    pub regions: Vec<Region>,
    pub evidence: Vec<String>,
    pub sample_bytes: usize,
    pub sample_entropy: f64,
    pub can_translate: bool,
    pub can_map_elf: bool,
    #[serde(skip)]
    code: Vec<CodeSpan>,
    #[serde(skip)]
    elf_loads: Vec<program::ElfLoad>,
}

impl Report {
    fn code_location(&self, address: u64) -> io::Result<(&CodeSpan, u64)> {
        if self.code.is_empty() {
            return Err(unsupported(
                "no supported executable code range in this input",
            ));
        }
        let mut candidates = self.code.iter().filter_map(|span| {
            let delta = address.checked_sub(span.address)?;
            (delta < span.len).then_some((span, delta))
        });
        let found = candidates
            .next()
            .ok_or_else(|| argument("address is outside the supported executable ranges"))?;
        if candidates.next().is_some() {
            return Err(invalid("ambiguous executable address"));
        }
        Ok(found)
    }
}

#[derive(Serialize)]
pub struct Region {
    pub name: String,
    pub offset: Option<u64>,
    pub stored_size: u64,
    pub size: u64,
    pub address: Option<u64>,
    pub executable: bool,
    pub compressed: bool,
}

#[derive(Clone, Copy)]
struct CodeSpan {
    isa: lift::Isa,
    address: u64,
    offset: u64,
    len: u64,
}

#[derive(Serialize)]
pub struct StringPage {
    pub found: Vec<FoundString>,
    pub next_offset: Option<u64>,
    pub truncated: bool,
}

#[derive(Serialize)]
pub struct FoundString {
    pub offset: u64,
    pub text: String,
    pub length: usize,
}

pub fn write_new(
    destination: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    match destination.symlink_metadata() {
        Ok(_) => {
            return Err(io::Error::new(
                ErrorKind::AlreadyExists,
                "output already exists",
            ));
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut staging = tempfile::NamedTempFile::new_in(parent)?;
    write(staging.as_file_mut())?;
    staging.as_file().sync_all()?;
    let mut staged_path = staging.into_temp_path();
    renamore::rename_exclusive(&staged_path, destination)?;
    staged_path.disable_cleanup(true);
    Ok(())
}

fn entropy(bytes: &[u8]) -> f64 {
    let mut counts = [0u32; 256];
    for &byte in bytes {
        counts[byte as usize] += 1;
    }
    counts
        .into_iter()
        .filter(|&count| count > 0)
        .map(|count| {
            let p = f64::from(count) / bytes.len() as f64;
            -p * p.log2()
        })
        .sum()
}

fn visible(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            safe.extend(c.escape_default());
        } else {
            safe.push(c);
        }
    }
    safe
}

fn printable(byte: u8) -> bool {
    (b' '..=b'~').contains(&byte)
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message.into())
}

fn argument(message: &'static str) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, message)
}

fn unsupported(message: impl Into<String>) -> io::Error {
    io::Error::new(ErrorKind::Unsupported, message.into())
}
