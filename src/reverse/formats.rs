mod consoles;
mod elf;
mod pe;

use std::io;
use std::path::Path;

use super::{Report, Source, gba, invalid, n64, visible};

const MAX_RECORDS: usize = 1024;
const MAX_NAME_TABLE: usize = 1024 * 1024;

pub(super) fn identify(source: &mut Source, sample: &[u8], report: &mut Report) -> io::Result<()> {
    if sample.starts_with(b"\x7fELF") {
        return elf::inspect(source, sample, report);
    }
    if sample.starts_with(b"MZ") {
        return pe::inspect(source, sample, report);
    }
    if sample.get(0x10..0x14) == Some(b"NRO0") {
        return consoles::nro(source, sample, report);
    }
    if sample.starts_with(b"NSO0") {
        return consoles::nso(source, sample, report);
    }
    if sample.starts_with(b"PFS0") {
        return consoles::pfs(source, report);
    }
    if n64::identify(sample, report) || gba::identify(sample, report) {
        return Ok(());
    }

    let signature = [
        (
            0,
            &b"SCE\0"[..],
            "Sony SELF/SPRX",
            "SCE container; for PS3 code, use a readable PPU ELF",
        ),
        (0, b"\x7fPKG", "Sony PKG", "Sony package signature"),
        (
            0,
            b"XEX2",
            "Xbox 360 XEX",
            "XEX2 executable container signature",
        ),
        (0, b"NES\x1a", "NES ROM", "iNES/NES 2.0 signature"),
        (0, b"\0asm", "WebAssembly", "WebAssembly signature"),
        (
            0,
            b"\0PSF",
            "PlayStation PSF",
            "PlayStation metadata signature",
        ),
        (0x200, b"NCA3", "Switch NCA", "readable NCA3 header"),
        (0x200, b"NCA2", "Switch NCA", "readable NCA2 header"),
        (
            0x8001,
            b"CD001",
            "ISO 9660",
            "ISO 9660 volume descriptor identifier",
        ),
    ]
    .into_iter()
    .find(|(offset, magic, _, _)| sample.get(*offset..*offset + magic.len()) == Some(*magic));
    if let Some((_, _, format, evidence)) = signature {
        report.format = format;
        report.confidence = "signature";
        report.evidence.push(evidence.to_owned());
    } else if let Some(header) = sample.get(0x100..0x138)
        && header.starts_with(b"HEAD")
    {
        let partition = View::little(header).u64(0x30);
        if partition >= 0x138
            && partition <= source.len.saturating_sub(4)
            && source.bytes(partition, 4)? == b"HFS0"
        {
            report.format = "Switch XCI";
            report.confidence = "signature";
            report
                .evidence
                .push("HEAD and root HFS0 signatures".to_owned());
        }
    }
    if report.confidence == "unknown" {
        let extension = Path::new(&source.name)
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase);
        if let Some(hint) = match extension.as_deref() {
            Some("nca") => Some("Switch NCA"),
            Some("xci") => Some("Switch XCI"),
            Some("nsp") => Some("Switch NSP"),
            Some("self" | "sprx") => Some("PS3 SELF/SPRX"),
            Some("nro") => Some("Switch NRO"),
            Some("nso") => Some("Switch NSO"),
            Some("iso") => Some("disc image"),
            Some("gba") => Some(gba::FORMAT),
            Some("z64" | "v64" | "n64") => Some(n64::FORMAT),
            _ => None,
        } {
            report.format = hint;
            report.confidence = "hint";
            report
                .evidence
                .push("file extension only; no validated header".to_owned());
        }
    }
    Ok(())
}

fn table(
    source: &mut Source,
    offset: u64,
    count: usize,
    stride: usize,
    minimum: usize,
) -> io::Result<Vec<u8>> {
    if count == 0 {
        return Ok(Vec::new());
    }
    if count > MAX_RECORDS || !(minimum..=256).contains(&stride) || offset == 0 {
        return Err(invalid("invalid or oversized binary table"));
    }
    source.bytes(offset, count * stride)
}

fn name(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .take(120)
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len().min(120));
    visible(&String::from_utf8_lossy(&bytes[..end]))
}

#[derive(Clone, Copy, PartialEq)]
enum Order {
    Little,
    Big,
}

/// Fixed-size records have been bounded and read before fields are decoded.
struct View<'a> {
    bytes: &'a [u8],
    order: Order,
}

impl<'a> View<'a> {
    fn little(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            order: Order::Little,
        }
    }

    fn u16(&self, index: usize) -> u16 {
        let bytes = self.bytes[index..index + 2].try_into().unwrap();
        match self.order {
            Order::Little => u16::from_le_bytes(bytes),
            Order::Big => u16::from_be_bytes(bytes),
        }
    }

    fn u32(&self, index: usize) -> u32 {
        let bytes = self.bytes[index..index + 4].try_into().unwrap();
        match self.order {
            Order::Little => u32::from_le_bytes(bytes),
            Order::Big => u32::from_be_bytes(bytes),
        }
    }

    fn u64(&self, index: usize) -> u64 {
        let bytes = self.bytes[index..index + 8].try_into().unwrap();
        match self.order {
            Order::Little => u64::from_le_bytes(bytes),
            Order::Big => u64::from_be_bytes(bytes),
        }
    }

    fn word(&self, wide: bool, offset32: usize, offset64: usize) -> u64 {
        if wide {
            self.u64(offset64)
        } else {
            self.u32(offset32).into()
        }
    }

    fn offset(&self, index: usize) -> u64 {
        self.u32(index).into()
    }
}
