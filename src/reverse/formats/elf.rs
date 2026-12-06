use std::io;

use super::{MAX_NAME_TABLE, Order, View, name, table};
use crate::reverse::{CodeSpan, Region, Report, Source, invalid, lift::Isa, program::ElfLoad};

pub(super) fn inspect(source: &mut Source, sample: &[u8], report: &mut Report) -> io::Result<()> {
    let wide = match sample.get(4) {
        Some(1) => false,
        Some(2) => true,
        _ => return Err(invalid("invalid ELF class")),
    };
    let order = match sample.get(5) {
        Some(1) => Order::Little,
        Some(2) => Order::Big,
        _ => return Err(invalid("invalid ELF byte order")),
    };
    let (header_size, program_size, section_size) = if wide { (64, 56, 64) } else { (52, 32, 40) };
    let header = sample
        .get(..header_size)
        .ok_or_else(|| invalid("truncated ELF header"))?;
    let h = View {
        bytes: header,
        order,
    };
    let kind = h.u16(16);
    let machine = h.u16(18);
    let sizes = if wide { 52 } else { 40 };
    let ph_count = usize::from(h.u16(sizes + 4));
    let sh_count = usize::from(h.u16(sizes + 8));
    let sh_names = usize::from(h.u16(sizes + 10));
    let ph_stride = usize::from(h.u16(sizes + 2));
    let sh_stride = usize::from(h.u16(sizes + 6));
    let ph_offset = h.word(wide, 28, 32);
    let sh_offset = h.word(wide, 32, 40);
    let entry = h.word(wide, 24, 24);
    let declared_size = usize::from(h.u16(sizes));
    if header[6] != 1 || h.u32(20) != 1 || declared_size < header_size {
        return Err(invalid("invalid ELF header version or size"));
    }
    source.check(0, declared_size as u64)?;
    if sh_count == 0 && sh_offset != 0 {
        return Err(invalid(
            "extended ELF section numbering is outside the inspection limit",
        ));
    }

    report.format = if wide { "ELF64" } else { "ELF32" };
    report.confidence = "structural";
    report.architecture = Some(match machine {
        3 => "x86",
        8 => "MIPS",
        20 => "PowerPC",
        21 => "PowerPC64",
        23 => "Cell SPU",
        40 => "ARM",
        62 => "x86-64",
        183 => "AArch64",
        243 => "RISC-V",
        _ => "unknown",
    });
    report.endian = Some(if order == Order::Little {
        "little"
    } else {
        "big"
    });
    report.entry_address = (entry != 0).then_some(entry);
    report
        .evidence
        .push(format!("ELF type {kind:#06x}, machine {machine:#06x}"));
    report
        .evidence
        .push(format!("{ph_count} program and {sh_count} section headers"));
    let isa = match (wide, order, machine, kind) {
        (true, Order::Big, 21, 2 | 3) => Some(Isa::PowerPc),
        (true, Order::Little, 183, 2 | 3) => Some(Isa::Aarch64),
        _ => None,
    };
    let programs = table(source, ph_offset, ph_count, ph_stride, program_size)?;
    let mut map_static = kind == 2 && isa.is_some();
    for (index, bytes) in programs.chunks_exact(ph_stride.max(1)).enumerate() {
        let p = View { bytes, order };
        match p.u32(0) {
            1 => {}
            2 | 3 => {
                map_static = false; // PT_DYNAMIC or PT_INTERP
                continue;
            }
            _ => continue,
        }
        let offset = p.word(wide, 4, 8);
        let address = p.word(wide, 8, 16);
        let len = p.word(wide, 16, 32);
        let size = p.word(wide, 20, 40);
        let flags = p.u32(if wide { 4 } else { 24 });
        if len > size || address.checked_add(size).is_none() {
            return Err(invalid("invalid ELF load segment size"));
        }
        if len != 0 {
            source.check(offset, len)?;
        }
        if map_static && size != 0 {
            report.elf_loads.push(ElfLoad {
                address,
                file_offset: offset,
                file_size: len,
                size,
                flags,
            });
        }
        let executable = flags & 1 != 0;
        report.regions.push(Region {
            name: format!("LOAD[{index}]"),
            offset: (len != 0).then_some(offset),
            stored_size: len,
            size,
            address: Some(address),
            executable,
            compressed: false,
        });
        if let Some(isa) = isa.filter(|_| executable && len >= 4) {
            report.code.push(CodeSpan {
                isa,
                address,
                offset,
                len,
            });
        }
    }

    if !map_static {
        report.elf_loads.clear();
    }

    let sections = table(source, sh_offset, sh_count, sh_stride, section_size)?;
    let mut names = Vec::new();
    if sh_names != 0 {
        let bytes = sections
            .chunks_exact(sh_stride.max(1))
            .nth(sh_names)
            .ok_or_else(|| invalid("ELF section name index is outside its table"))?;
        let strings = View { bytes, order };
        let len = strings.word(wide, 20, 32);
        if strings.u32(4) != 3 {
            return Err(invalid("ELF section names must use a string table"));
        }
        if len <= MAX_NAME_TABLE as u64 {
            names = source.bytes(strings.word(wide, 16, 24), len as usize)?;
        }
    }
    for (index, bytes) in sections.chunks_exact(sh_stride.max(1)).enumerate().skip(1) {
        let s = View { bytes, order };
        let kind = s.u32(4);
        let flags = s.word(wide, 8, 8);
        let addr = s.word(wide, 12, 16);
        let offset = s.word(wide, 16, 24);
        let size = s.word(wide, 20, 32);
        let len = if kind == 8 { 0 } else { size };
        if len != 0 {
            source.check(offset, len)?;
        }
        let section_name = names
            .get(s.u32(0) as usize..)
            .map(name)
            .filter(|value| !value.is_empty());
        report.regions.push(Region {
            name: section_name.unwrap_or_else(|| format!("section[{index}]")),
            offset: (len != 0).then_some(offset),
            stored_size: len,
            size,
            address: (flags & 2 != 0).then_some(addr),
            executable: flags & 4 != 0,
            compressed: flags & 0x800 != 0,
        });
    }
    Ok(())
}
