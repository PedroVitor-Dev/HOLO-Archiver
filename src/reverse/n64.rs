//! Cartridge inspection and offline Nintendo 64 export.

use std::io::{self, Write};

use serde::Serialize;

use super::{Report, Source, gba::header_text, invalid};

mod aot;
pub use aot::{StaticReport, StaticSettings, static_source};

#[cfg(all(windows, target_arch = "x86_64"))]
mod windows;
#[cfg(all(windows, target_arch = "x86_64"))]
pub use windows::{BuildReport, BuildSettings, build};

pub(super) const FORMAT: &str = "Nintendo 64 ROM";
const HEADER_BYTES: usize = 64;
const MIN_ROM_BYTES: u64 = 0x1004;
const MAX_ROM_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ByteOrder {
    Z64,
    V64,
    N64,
}

impl ByteOrder {
    fn from_magic(magic: &[u8]) -> Option<Self> {
        match magic {
            b"\x80\x37\x12\x40" => Some(Self::Z64),
            b"\x37\x80\x40\x12" => Some(Self::V64),
            b"\x40\x12\x37\x80" => Some(Self::N64),
            _ => None,
        }
    }

    fn normalize(self, bytes: &mut [u8]) {
        match self {
            Self::Z64 => {}
            Self::V64 => {
                for pair in bytes.chunks_exact_mut(2) {
                    pair.swap(0, 1);
                }
            }
            Self::N64 => {
                for word in bytes.chunks_exact_mut(4) {
                    word.reverse();
                }
            }
        }
    }
}

#[derive(Serialize)]
pub struct Cartridge {
    pub title: String,
    pub game_code: String,
    pub revision: u8,
    pub entrypoint: u32,
    pub byte_order: ByteOrder,
    pub size: u64,
}

pub fn inspect(source: &mut Source) -> io::Result<Cartridge> {
    if !valid_size(source.len) {
        return Err(invalid("invalid Nintendo 64 cartridge size"));
    }
    let mut header = [0; HEADER_BYTES];
    source.read(0, &mut header)?;
    cartridge(&header, source.len)
        .ok_or_else(|| invalid("invalid Nintendo 64 header or entrypoint"))
}

pub(super) fn identify(sample: &[u8], report: &mut Report) -> bool {
    let Some(cart) = cartridge(sample, report.size) else {
        return false;
    };
    report.format = FORMAT;
    report.confidence = "structural";
    report.architecture = Some("MIPS III");
    report.endian = Some(match cart.byte_order {
        ByteOrder::Z64 => "big",
        ByteOrder::V64 => "pair-swapped",
        ByteOrder::N64 => "little",
    });
    report.entry_address = Some(u64::from(cart.entrypoint));
    report.evidence.push(format!(
        "Nintendo 64 cartridge: {} / {}; revision {}",
        cart.title, cart.game_code, cart.revision
    ));
    true
}

fn valid_size(size: u64) -> bool {
    (MIN_ROM_BYTES..=MAX_ROM_BYTES).contains(&size) && size.is_multiple_of(4)
}

fn cartridge(input: &[u8], size: u64) -> Option<Cartridge> {
    if !valid_size(size) {
        return None;
    }
    let mut header: [u8; HEADER_BYTES] = input.get(..HEADER_BYTES)?.try_into().ok()?;
    let byte_order = ByteOrder::from_magic(&header[..4])?;
    byte_order.normalize(&mut header);
    let entrypoint = u32::from_be_bytes(header[8..12].try_into().ok()?);
    let kseg = entrypoint & 0xe000_0000;
    if entrypoint % 4 != 0 || !matches!(kseg, 0x8000_0000 | 0xa000_0000) {
        return None;
    }
    Some(Cartridge {
        title: header_text(&header[0x20..0x34]),
        game_code: header_text(&header[0x3b..0x3f]),
        revision: header[0x3f],
        entrypoint,
        byte_order,
        size,
    })
}

fn copy_cartridge(
    source: &mut Source,
    output: &mut dyn Write,
    source_order: Option<ByteOrder>,
    mut check: impl FnMut() -> io::Result<()>,
) -> io::Result<()> {
    let mut buffer = vec![0; 256 * 1024];
    let mut offset = 0;
    while offset < source.len {
        check()?;
        let len = (source.len - offset).min(buffer.len() as u64) as usize;
        let bytes = &mut buffer[..len];
        source.read(offset, bytes)?;
        if let Some(order) = source_order {
            order.normalize(bytes);
        }
        output.write_all(bytes)?;
        offset += len as u64;
    }
    Ok(())
}
