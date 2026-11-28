use std::io;

use super::super::invalid;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Domain {
    General,
    Text,
    Code,
    Log,
    Tabular,
    Binary,
}

impl Domain {
    pub fn parse(domain: &str) -> io::Result<Self> {
        match domain {
            "general" => Ok(Self::General),
            "text" => Ok(Self::Text),
            "code" => Ok(Self::Code),
            "log" => Ok(Self::Log),
            "tabular" => Ok(Self::Tabular),
            "binary" => Ok(Self::Binary),
            _ => Err(invalid(
                "domain must be general, text, code, log, tabular, or binary",
            )),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Text => "text",
            Self::Code => "code",
            Self::Log => "log",
            Self::Tabular => "tabular",
            Self::Binary => "binary",
        }
    }

    pub(super) fn is_text(self) -> bool {
        matches!(self, Self::Text | Self::Code | Self::Log | Self::Tabular)
    }
}

pub(in crate::archive) fn packed_signature(bytes: &[u8]) -> bool {
    [
        b"PK\x03\x04".as_slice(),
        b"PK\x05\x06",
        b"\x1f\x8b",
        b"7z\xbc\xaf\x27\x1c",
        b"Rar!\x1a\x07",
        b"\x28\xb5\x2f\xfd",
        b"\x89PNG\r\n\x1a\n",
        b"\xff\xd8\xff",
        b"GIF87a",
        b"GIF89a",
        b"fLaC",
        b"OggS",
        b"\x1a\x45\xdf\xa3",
    ]
    .iter()
    .any(|magic| bytes.starts_with(magic))
        || bytes.get(4..8) == Some(b"ftyp")
        || bytes.get(..4) == Some(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")
}

pub(super) fn classify(path: &str, bytes: &[u8]) -> (Domain, bool) {
    let extension = path
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase());
    let mut counts = [0_u64; 256];
    let starts = [0, bytes.len() / 2, bytes.len().saturating_sub(1024)];
    let mut total = 0_u64;
    let mut controls = 0;
    let mut readable = 0;
    // Avoid counting the same bytes repeatedly for short chunks.
    let mut previous_end = 0;
    for start in starts {
        let end = (start + 1024).min(bytes.len());
        if end <= previous_end {
            continue;
        }
        for &byte in &bytes[start.max(previous_end)..end] {
            counts[byte as usize] += 1;
            total += 1;
            controls +=
                u64::from(byte <= 31 && !matches!(byte, b'\n' | b'\r' | b'\t') || byte == 127);
            readable +=
                u64::from(byte.is_ascii_graphic() || matches!(byte, b' ' | b'\n' | b'\r' | b'\t'));
        }
        previous_end = end;
    }
    let concentration: u64 = counts.iter().map(|count| count * count).sum();
    let high_entropy = total >= 2048 && concentration * 225 <= total * total;
    let domain = if counts[0] == 0 && controls * 100 <= total && readable * 5 >= total * 3 {
        match extension.as_deref() {
            Some(
                "rs" | "c" | "cpp" | "h" | "py" | "js" | "ts" | "go" | "java" | "cs" | "sh" | "ps1"
                | "html" | "css",
            ) => Domain::Code,
            Some("log") => Domain::Log,
            Some("csv" | "tsv" | "json" | "jsonl" | "sql" | "xml" | "toml" | "yaml" | "yml") => {
                Domain::Tabular
            }
            _ => Domain::Text,
        }
    } else {
        Domain::Binary
    };
    (domain, high_entropy)
}
