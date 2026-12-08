//! Offline cartridge validation shared by inspection and the Windows exporter.

use std::io;

use serde::Serialize;

use super::{Report, Source, invalid};

#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
pub(super) mod menu_text;
#[cfg(all(windows, target_arch = "x86_64"))]
pub(super) mod windows;
#[cfg(all(windows, target_arch = "x86_64"))]
pub use windows::{BuildReport, BuildSettings, build};

const HEADER_BYTES: usize = 0xc0;
const MAX_ROM_BYTES: u64 = 32 * 1024 * 1024;
pub(super) const FORMAT: &str = "Game Boy Advance ROM";

#[derive(Serialize)]
pub struct Cartridge {
    pub title: String,
    pub game_code: String,
    pub revision: u8,
    pub size: u64,
}

pub fn inspect(source: &mut Source) -> io::Result<Cartridge> {
    if !(HEADER_BYTES as u64..=MAX_ROM_BYTES).contains(&source.len) {
        return Err(invalid(
            "a GBA cartridge image must have 192 bytes to 32 MiB",
        ));
    }
    let mut header = [0; HEADER_BYTES];
    source.read(0, &mut header)?;
    cartridge(&header, source.len)
        .ok_or_else(|| invalid("invalid GBA cartridge header or header checksum"))
}

pub(super) fn identify(sample: &[u8], report: &mut Report) -> bool {
    // Identification of a nameless image also requires the cartridge's reset branch.
    if sample.get(3) != Some(&0xea) || report.size > MAX_ROM_BYTES {
        return false;
    }
    let Some(header) = sample
        .get(..HEADER_BYTES)
        .and_then(|header| cartridge(header, report.size))
    else {
        return false;
    };
    report.format = FORMAT;
    report.confidence = "structural";
    report.architecture = Some("ARM7TDMI");
    report.endian = Some("little");
    report.entry_address = Some(0x0800_0000);
    report
        .evidence
        .push("GBA reset branch and valid cartridge header checksum".into());
    report.evidence.push(format!(
        "Cartridge: {} / {}; revision {}",
        header.title, header.game_code, header.revision
    ));
    true
}

fn cartridge(header: &[u8], size: u64) -> Option<Cartridge> {
    let checksum = header[0xa0..0xbd]
        .iter()
        .fold(0u8, |sum, byte| sum.wrapping_sub(*byte))
        .wrapping_sub(0x19);
    if header[0xb2] != 0x96 || header[0xbd] != checksum {
        return None;
    }
    Some(Cartridge {
        title: header_text(&header[0xa0..0xac]),
        game_code: header_text(&header[0xac..0xb0]),
        revision: header[0xbc],
        size,
    })
}

pub(super) fn header_text(bytes: &[u8]) -> String {
    bytes
        .split(|&byte| byte == 0)
        .next()
        .unwrap_or_default()
        .iter()
        .map(|&byte| if byte.is_ascii_graphic() { byte } else { b' ' })
        .map(char::from)
        .collect::<String>()
        .trim()
        .to_owned()
}
