use std::collections::BTreeMap;
use std::ffi::{CString, OsString};
use std::fs::{self, File};
use std::io::{self, BufRead, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use caseless::Caseless;
use unicode_normalization::UnicodeNormalization;

mod libarchive;
mod sevenzip;

use libarchive::{Header, Reader};

pub const USAGE: &str = "\
  holo compat list ARCHIVE [--password-stdin]
  holo compat test ARCHIVE [--password-stdin]
  holo compat extract ARCHIVE NEW_DIRECTORY [--password-stdin]
  holo compat extract-entry ARCHIVE ENTRY NEW_FILE [--password-stdin]
  holo compat export zip|7z SOURCE NEW_ARCHIVE [--7z EXECUTABLE]
  holo compat export-split zip|7z SOURCE NEW_DIRECTORY ARCHIVE_NAME SIZE [--7z EXECUTABLE]
Read commands also accept --7z EXECUTABLE to select the 7-Zip decoder.";

pub fn run(mut args: &[OsString]) -> io::Result<()> {
    let mut password = None;
    let mut tool = None;
    loop {
        match args {
            [rest @ .., flag] if flag == "--password-stdin" && password.is_none() => {
                let mut text = String::new();
                let count = io::stdin().lock().take(4097).read_line(&mut text)?;
                if count > 4096 || !text.ends_with('\n') {
                    return Err(invalid("expected a password line of at most 4095 bytes"));
                }
                text.pop();
                if text.ends_with('\r') {
                    text.pop();
                }
                password = Some(CString::new(text)?);
                args = rest;
            }
            [rest @ .., flag, path] if flag == "--7z" && tool.is_none() => {
                tool = Some(Path::new(path));
                args = rest;
            }
            _ => break,
        }
    }
    match args {
        [] => {
            crate::lang::say!("{USAGE}");
            Ok(())
        }
        [help] if help == "--help" => {
            crate::lang::say!("{USAGE}");
            Ok(())
        }
        [operation, format, source, output] if operation == "export" && password.is_none() => {
            let format = export_format(format)?;
            sevenzip::export(tool, format, Path::new(source), Path::new(output))
        }
        [operation, format, source, output, name, size]
            if operation == "export-split" && password.is_none() =>
        {
            let format = export_format(format)?;
            let name = name
                .to_str()
                .ok_or_else(|| invalid("archive name must be UTF-8"))?;
            check_component(name)?;
            if name.contains(['/', '\\'])
                || !name.to_ascii_lowercase().ends_with(&format!(".{format}"))
            {
                return Err(invalid(
                    "provide a single archive filename with the requested extension",
                ));
            }
            let size = volume_size(size)?;
            sevenzip::export_split(
                tool,
                format,
                Path::new(source),
                Path::new(output),
                name,
                size,
            )
        }
        [operation, input, rest @ ..] => {
            let action = match (operation.to_str(), rest) {
                (Some("list"), []) => Action::List,
                (Some("test"), []) => Action::Test,
                (Some("extract"), [directory]) => Action::Extract(Path::new(directory)),
                (Some("extract-entry"), [entry, output]) => Action::Entry(
                    entry
                        .to_str()
                        .ok_or_else(|| invalid("entry must be UTF-8"))?,
                    Path::new(output),
                ),
                _ => return Err(invalid(USAGE)),
            };
            let input = Path::new(input);
            let numbered = input
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("001") || ext.eq_ignore_ascii_case("r00")
                });
            if tool.is_some() || numbered || std::env::var_os("HOLO_7Z").is_some() {
                sevenzip::read(tool, input, action, password.as_deref())
            } else {
                match read_libarchive(input, &action, password.as_deref()) {
                    Err(error)
                        if error.kind() == io::ErrorKind::Unsupported
                            && sevenzip::executable(None).is_ok() =>
                    {
                        sevenzip::read(None, input, action, password.as_deref())
                    }
                    result => result,
                }
            }
        }
        _ => Err(invalid(USAGE)),
    }
}

fn export_format(format: &std::ffi::OsStr) -> io::Result<&'static str> {
    match format.to_str() {
        Some("zip") => Ok("zip"),
        Some("7z") => Ok("7z"),
        _ => Err(invalid("export supports zip and 7z")),
    }
}

fn volume_size(size: &std::ffi::OsStr) -> io::Result<u64> {
    let size = size
        .to_str()
        .ok_or_else(|| invalid("volume size must be ASCII"))?;
    let digits = size.trim_end_matches(['K', 'M', 'G', 'k', 'm', 'g']);
    let unit = match &size[digits.len()..] {
        "" => 1,
        "k" | "K" => 1024,
        "m" | "M" => 1024 * 1024,
        "g" | "G" => 1024 * 1024 * 1024,
        _ => return Err(invalid("invalid volume size suffix")),
    };
    digits
        .parse::<u64>()
        .ok()
        .and_then(|size| size.checked_mul(unit))
        .filter(|size| *size >= 1024)
        .ok_or_else(|| invalid("volume size must be at least 1 KiB"))
}

enum Action<'a> {
    List,
    Test,
    Extract(&'a Path),
    Entry(&'a str, &'a Path),
}

fn read_libarchive(
    input: &Path,
    action: &Action<'_>,
    password: Option<&std::ffi::CStr>,
) -> io::Result<()> {
    let meta = fs::metadata(input)?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(invalid("input must be a nonempty archive file"));
    }
    check_rar(input)?;
    if !matches!(action, Action::List) {
        verify_gzip(input)?;
    }
    let mut reader = Reader::open(&std::path::absolute(input)?, password)?;
    if matches!(action, Action::Extract(_)) {
        holo_archiver::progress::plan(meta.len(), 0);
    }
    let mut header = reader.next()?;
    let (format, raw) = reader.format()?;
    let mut entries = Entries::default();
    let mut total = 0_u64;
    let staging = match action {
        Action::Extract(destination) => Some(stage(destination)?),
        _ => None,
    };
    let mut selected = false;
    while let Some(mut item) = header {
        if raw {
            item.path = stream_name(input)?;
        }
        let Some(path) = entries.record(&item)? else {
            header = reader.next()?;
            continue;
        };
        match action {
            Action::List => {}
            Action::Test if item.regular => {
                copy_data(&mut reader, &mut io::sink(), &item)?;
            }
            Action::Test => {}
            Action::Extract(_) => {
                let target = staging.as_ref().unwrap().path().join(&path);
                if item.directory {
                    fs::create_dir_all(&target)?;
                } else {
                    require_regular(&item)?;
                    fs::create_dir_all(target.parent().unwrap())?;
                    let file = File::create_new(target)?;
                    write_data(&mut reader, &item, file)?;
                }
            }
            Action::Entry(entry, destination) if *entry == path => {
                require_regular(&item)?;
                let staged = stage(destination)?;
                let temp = staged.path().join("entry");
                write_data(&mut reader, &item, File::create_new(&temp)?)?;
                renamore::rename_exclusive(&temp, destination)?;
                selected = true;
                break;
            }
            Action::Entry(..) => {}
        }
        if !item.directory {
            total += 1;
            if matches!(action, Action::Extract(_)) {
                holo_archiver::progress::file_done();
            }
        }
        header = reader.next()?;
        reader.report();
    }
    match action {
        Action::List => entries.print(&format, meta.len()),
        Action::Test => {
            println!("OK\t{total}\t{format}");
            Ok(())
        }
        Action::Extract(destination) => {
            publish(staging.unwrap(), destination)?;
            holo_archiver::progress::reach(meta.len());
            Ok(())
        }
        Action::Entry(entry, _) if !selected => Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("entry not found: {entry}"),
        )),
        Action::Entry(..) => Ok(()),
    }
}

fn verify_gzip(input: &Path) -> io::Result<()> {
    let mut file = File::open(input)?;
    let mut signature = [0; 2];
    if file.read(&mut signature)? != signature.len() {
        return Ok(());
    }
    if signature == [0x1f, 0x8b] {
        // libarchive decodes gzip but does not validate the member CRC32 and ISIZE.
        file.rewind()?;
        io::copy(
            &mut flate2::read::MultiGzDecoder::new(file),
            &mut io::sink(),
        )?;
    }
    Ok(())
}

fn stream_name(input: &Path) -> io::Result<String> {
    let name = input
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| invalid("stream filename is not UTF-8"))?;
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    Ok(match extension.to_ascii_lowercase().as_str() {
        "tgz" | "tbz" | "tbz2" | "txz" => format!("{stem}.tar"),
        "gz" | "bz2" | "xz" | "lzma" | "lz4" | "z" | "zst" if !stem.is_empty() => stem.to_owned(),
        _ => "data".to_owned(),
    })
}

#[derive(Default)]
struct Entries(BTreeMap<String, Record>);

struct Record {
    path: String,
    directory: bool,
    explicit: bool,
    size: Option<u64>,
}

impl Entries {
    fn record(&mut self, item: &Header) -> io::Result<Option<String>> {
        let raw = item.path.replace('\\', "/");
        let without_dot = raw.trim_start_matches("./");
        let normalized = if item.directory {
            without_dot.strip_suffix('/').unwrap_or(without_dot)
        } else {
            without_dot
        };
        if item.directory && (normalized == "." || (normalized.is_empty() && raw.starts_with("./")))
        {
            return Ok(None);
        }
        if normalized.is_empty() || normalized.len() > 4096 {
            return Err(invalid(format!("invalid archive path: {:?}", item.path)));
        }
        for component in normalized.split('/') {
            check_component(component)?;
        }
        for (end, _) in normalized.match_indices('/') {
            self.insert(&normalized[..end], true, false, None)?;
        }
        self.insert(normalized, item.directory, true, item.size)?;
        Ok(Some(normalized.to_owned()))
    }

    fn insert(
        &mut self,
        path: &str,
        directory: bool,
        explicit: bool,
        size: Option<u64>,
    ) -> io::Result<()> {
        let key: String = path.nfd().default_case_fold().nfd().collect();
        match self.0.get_mut(&key) {
            Some(previous)
                if previous.path == path
                    && previous.directory
                    && directory
                    && !(previous.explicit && explicit) =>
            {
                previous.explicit |= explicit;
            }
            Some(_) => {
                return Err(invalid(format!(
                    "duplicate or conflicting archive path: {path:?}"
                )));
            }
            None => {
                self.0.insert(
                    key,
                    Record {
                        path: path.to_owned(),
                        directory,
                        explicit,
                        size,
                    },
                );
            }
        }
        Ok(())
    }

    fn print(self, format: &str, archive_bytes: u64) -> io::Result<()> {
        let mut out = io::stdout().lock();
        let format = format.replace(|character: char| character.is_control(), " ");
        writeln!(
            out,
            "archive\tformat={format}\tsource=folder\tindex=no\tbytes={archive_bytes}"
        )?;
        for record in self.0.values() {
            if record.directory {
                writeln!(out, "dir\t-\t-\t-\t{}", record.path)?;
            } else {
                let size = record
                    .size
                    .map_or_else(|| "0".to_owned(), |size| size.to_string());
                writeln!(out, "file\t{size}\t0\t-\t{}", record.path)?;
            }
        }
        Ok(())
    }
}

fn check_component(component: &str) -> io::Result<()> {
    let reserved = component
        .split('.')
        .next()
        .unwrap()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    let device = matches!(
        reserved.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || reserved
        .strip_prefix("COM")
        .or_else(|| reserved.strip_prefix("LPT"))
        .is_some_and(|number| {
            matches!(
                number,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        });
    if component.is_empty()
        || component.ends_with(['.', ' '])
        || component
            .chars()
            .any(|character| character.is_control() || "<>:\"|?*".contains(character))
        || device
    {
        return Err(invalid(format!(
            "unsafe archive path component: {component:?}"
        )));
    }
    Ok(())
}

fn require_regular(header: &Header) -> io::Result<()> {
    if !header.regular {
        return Err(invalid(format!(
            "cannot extract link or special entry: {:?}",
            header.path
        )));
    }
    Ok(())
}

fn copy_data(reader: &mut impl Read, output: &mut impl Write, header: &Header) -> io::Result<()> {
    // A declared size bounds writes even if a backend returns a malformed stream.
    let count = match header.size {
        Some(size) => io::copy(&mut reader.take(size.saturating_add(1)), output)?,
        None => io::copy(reader, output)?,
    };
    if header.size.is_some_and(|size| size != count) {
        return Err(invalid(format!("entry size mismatch: {:?}", header.path)));
    }
    Ok(())
}

fn write_data(reader: &mut impl Read, header: &Header, file: File) -> io::Result<()> {
    let mut output = BufWriter::new(file);
    copy_data(reader, &mut output, header)?;
    output.flush()?;
    if let Some((seconds, nanos)) = header.modified {
        let time = if seconds < 0 {
            UNIX_EPOCH.checked_sub(Duration::from_secs(seconds.unsigned_abs()))
        } else {
            UNIX_EPOCH.checked_add(Duration::from_secs(seconds as u64))
        };
        if let Some(time) =
            time.and_then(|time| time.checked_add(Duration::from_nanos(nanos.into())))
        {
            output.get_ref().set_modified(time)?;
        }
    }
    Ok(())
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn stage(destination: &Path) -> io::Result<tempfile::TempDir> {
    if destination.symlink_metadata().is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination already exists",
        ));
    }
    tempfile::Builder::new()
        .prefix(".holo-compat-")
        .tempdir_in(parent(destination))
}

fn publish(staging: tempfile::TempDir, destination: &Path) -> io::Result<()> {
    renamore::rename_exclusive(staging.path(), destination)?;
    let _path: PathBuf = staging.keep();
    Ok(())
}

fn check_rar(path: &Path) -> io::Result<()> {
    let mut file = File::open(path)?;
    let mut head = [0; 32];
    let count = file.read(&mut head)?;
    let head = &head[..count];
    let unsupported = |message| io::Error::new(io::ErrorKind::Unsupported, message);
    if head.starts_with(b"Rar!\x1a\x07\x00") {
        if head.get(9) == Some(&0x73) && head.get(10).is_some_and(|flags| flags & 1 != 0) {
            return Err(unsupported(
                "RAR volumes require the 7-Zip decoder (--7z EXECUTABLE)",
            ));
        }
        return Ok(());
    }
    if !head.starts_with(b"Rar!\x1a\x07\x01\x00") {
        return Ok(());
    }
    let mut main = head.get(12..).unwrap_or_default();
    let _ = vint(&mut main);
    match vint(&mut main) {
        Some(4) => {
            return Err(unsupported(
                "RAR encrypted headers require the 7-Zip decoder (--7z EXECUTABLE)",
            ));
        }
        Some(1) => {
            let flags = vint(&mut main).unwrap_or(0);
            for bit in [1, 2] {
                if flags & bit != 0 {
                    let _ = vint(&mut main);
                }
            }
            if vint(&mut main).is_some_and(|flags| flags & 1 != 0) {
                return Err(unsupported(
                    "RAR volumes require the 7-Zip decoder (--7z EXECUTABLE)",
                ));
            }
        }
        _ => return Err(invalid("invalid RAR5 main header")),
    }
    // libarchive builds can retry indefinitely on a RAR5 prefix with no end block.
    let size = file.metadata()?.len();
    let length = size.min(64) as usize;
    file.seek(SeekFrom::End(-(length as i64)))?;
    let mut tail = vec![0; length];
    file.read_exact(&mut tail)?;
    for block in tail.windows(8).enumerate().map(|(index, _)| &tail[index..]) {
        let (stored, data) = block.split_at(4);
        let mut payload = data;
        if vint(&mut payload) == Some(payload.len() as u64)
            && vint(&mut payload) == Some(5)
            && u32::from_le_bytes(stored.try_into().unwrap()) == crc32(data)
        {
            return Ok(());
        }
    }
    Err(invalid("incomplete or damaged RAR5 end block"))
}

fn vint(data: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..63).step_by(7) {
        let (&byte, rest) = data.split_first()?;
        *data = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0_u32, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xedb88320 & 0_u32.wrapping_sub(crc & 1))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};

    #[test]
    fn validates_the_checksum_of_every_gzip_member() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let input = dir.path().join("members.gz");
        let mut data = Vec::new();
        for bytes in [b"first".as_slice(), b"second".as_slice()] {
            let mut gzip = GzEncoder::new(&mut data, Compression::fast());
            gzip.write_all(bytes)?;
            gzip.finish()?;
        }
        fs::write(&input, &data)?;
        verify_gzip(&input)?;
        let checksum = data.len() - 8;
        data[checksum] ^= 1;
        fs::write(&input, data)?;
        assert!(verify_gzip(&input).is_err());
        Ok(())
    }

    #[test]
    fn rejects_unsafe_names_and_case_collisions() {
        let header = |path: &str| Header {
            path: path.to_owned(),
            directory: false,
            regular: true,
            size: Some(0),
            modified: None,
        };
        let mut entries = Entries::default();
        for path in [
            "../outside",
            "/absolute",
            r"C:\absolute",
            "dir/COM1.log",
            "dir/n:stream",
        ] {
            assert!(entries.record(&header(path)).is_err(), "{path}");
        }
        assert!(entries.record(&header("docs/ReadMe.txt")).is_ok());
        assert!(entries.record(&header("DOCS/readme.txt")).is_err());
    }
}
