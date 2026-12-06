use std::io;

use serde::Serialize;

const MAX_LOADS: usize = 64;
const MAX_MAPPED: u64 = 1024 * 1024;
const MAX_INITIAL: u64 = 128 * 1024;

use super::super::{Source, invalid, unsupported};

pub(in crate::reverse) struct ElfLoad {
    pub address: u64,
    pub file_offset: u64,
    pub file_size: u64,
    pub size: u64,
    pub flags: u32,
}

#[derive(Serialize)]
pub(super) struct MappedSegment {
    pub address: u64,
    pub size: u64,
    pub buffer_offset: usize,
    pub readable: bool,
    pub writable: bool,
    #[serde(skip)]
    pub data: Vec<u8>,
}

#[derive(Default, Serialize)]
pub(in crate::reverse) struct MemoryImage {
    pub(super) segments: Vec<MappedSegment>,
    pub(super) mapped_bytes: usize,
    pub(super) initialized_bytes: usize,
}

impl MemoryImage {
    pub(in crate::reverse) fn read(source: &mut Source, ranges: &[ElfLoad]) -> io::Result<Self> {
        if ranges.is_empty() {
            return Err(unsupported(
                "--map-elf requires a statically linked ELF executable",
            ));
        }
        if ranges.len() > MAX_LOADS {
            return Err(unsupported("ELF exceeds the 64-segment mapping limit"));
        }
        let mut ranges: Vec<_> = ranges.iter().collect();
        ranges.sort_unstable_by_key(|region| region.address);
        let mut previous_end = 0;
        let mut image = Self::default();
        for region in ranges {
            if region.address < previous_end {
                return Err(invalid("overlapping ELF memory segments"));
            }
            previous_end = region
                .address
                .checked_add(region.size)
                .ok_or_else(|| invalid("invalid ELF memory range"))?;
            if region.flags & 3 == 3 {
                return Err(unsupported("ELF has a writable executable segment"));
            }
            let mapped = (image.mapped_bytes as u64).saturating_add(region.size);
            let initial = (image.initialized_bytes as u64).saturating_add(region.file_size);
            if mapped > MAX_MAPPED || initial > MAX_INITIAL {
                return Err(unsupported(
                    "ELF exceeds the 1 MiB mapped or 128 KiB initialized image limit",
                ));
            }
            let data = if region.file_size != 0 {
                source.bytes(region.file_offset, region.file_size as usize)?
            } else {
                Vec::new()
            };
            image.segments.push(MappedSegment {
                address: region.address,
                size: region.size,
                buffer_offset: image.mapped_bytes,
                readable: region.flags & 4 != 0,
                writable: region.flags & 2 != 0,
                data,
            });
            image.mapped_bytes = mapped as usize;
            image.initialized_bytes = initial as usize;
        }
        Ok(image)
    }
}
