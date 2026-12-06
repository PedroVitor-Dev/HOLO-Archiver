use std::io;

use super::{MAX_NAME_TABLE, View, name, table};
use crate::reverse::{CodeSpan, Region, Report, Source, invalid, lift::Isa};

const SEGMENTS: [&str; 3] = [".text", ".rodata", ".data"];

pub(super) fn nro(source: &mut Source, sample: &[u8], report: &mut Report) -> io::Result<()> {
    const HEADER: u64 = 0x80;
    let header = sample
        .get(..HEADER as usize)
        .ok_or_else(|| invalid("truncated NRO header"))?;
    let h = View::little(header);
    let image_size = h.offset(0x18);
    if image_size < HEADER || h.u32(0x14) != 0 {
        return Err(invalid("invalid NRO version or image size"));
    }
    source.check(0, image_size)?;
    switch(report, "Switch NRO", "NRO0 header");
    report.evidence.push(format!(
        "NRO image {image_size:#x} bytes, BSS {:#x}",
        h.u32(0x38)
    ));
    let mut end = 0;
    for (index, &name) in SEGMENTS.iter().enumerate() {
        let pos = 0x20 + 8 * index;
        let offset = h.offset(pos);
        let size = h.offset(pos + 4);
        if size == 0 {
            continue;
        }
        if offset < end || offset + size > image_size || (index == 0 && offset != 0) {
            return Err(invalid("invalid NRO segment range"));
        }
        end = offset + size;
        let executable = index == 0 && size >= HEADER + 4;
        report.regions.push(Region {
            name: name.to_owned(),
            offset: Some(offset),
            stored_size: size,
            size,
            address: Some(offset),
            executable,
            compressed: false,
        });
        if executable {
            // .text includes NroStart and NroHeader; do not translate the file header.
            report.code.push(CodeSpan {
                isa: Isa::Aarch64,
                address: HEADER,
                offset: HEADER,
                len: size - HEADER,
            });
        }
    }
    if source.len - image_size >= 4 && source.bytes(image_size, 4)? == b"ASET" {
        const ASSETS_HEADER: usize = 56;
        let header = source.bytes(image_size, ASSETS_HEADER)?;
        let a = View::little(&header);
        if a.u32(4) != 0 {
            return Err(invalid("unsupported NRO ASET version"));
        }
        for (index, &name) in ["icon", "control.nacp", "RomFS"].iter().enumerate() {
            let position = 8 + index * 16;
            let relative = a.u64(position);
            let len = a.u64(position + 8);
            if len == 0 {
                continue;
            }
            let start = image_size
                .checked_add(relative)
                .filter(|_| relative >= ASSETS_HEADER as u64)
                .ok_or_else(|| invalid("invalid NRO asset offset"))?;
            source.check(start, len)?;
            report.regions.push(stored(name.to_owned(), start, len));
        }
        report.evidence.push("ASET asset table".to_owned());
    }
    Ok(())
}

pub(super) fn nso(source: &mut Source, sample: &[u8], report: &mut Report) -> io::Result<()> {
    const HEADER: u64 = 0x100;
    let header = sample
        .get(..HEADER as usize)
        .ok_or_else(|| invalid("truncated NSO header"))?;
    let h = View::little(header);
    let flags = h.u32(0x0c);
    if h.u32(4) != 0 {
        return Err(invalid("unsupported NSO version"));
    }
    switch(report, "Switch NSO", "NSO0 header");
    report
        .evidence
        .push(format!("NSO segment flags {flags:#010x}"));
    for (index, &name) in SEGMENTS.iter().enumerate() {
        let pos = 0x10 + 16 * index;
        let offset = h.offset(pos);
        let address = h.offset(pos + 4);
        let size = h.offset(pos + 8);
        if size == 0 {
            continue;
        }
        let compressed = flags & (1 << index) != 0;
        let stored_size = if compressed {
            h.offset(0x60 + 4 * index)
        } else {
            size
        };
        if offset < HEADER || stored_size == 0 {
            return Err(invalid("invalid NSO segment location"));
        }
        source.check(offset, stored_size)?;
        report.regions.push(Region {
            name: name.to_owned(),
            offset: Some(offset),
            stored_size,
            size,
            address: Some(address),
            executable: index == 0,
            compressed,
        });
        if index == 0 {
            if compressed {
                report
                    .evidence
                    .push("compressed NSO .text; only the stored bytes can be exported".to_owned());
            } else if size >= 4 {
                report.code.push(CodeSpan {
                    isa: Isa::Aarch64,
                    address,
                    offset,
                    len: size,
                });
            }
        }
    }
    Ok(())
}

pub(super) fn pfs(source: &mut Source, report: &mut Report) -> io::Result<()> {
    let bytes = source.bytes(0, 16)?;
    let h = View::little(&bytes);
    let count = h.u32(4) as usize;
    let names_len = h.u32(8) as usize;
    if names_len > MAX_NAME_TABLE {
        return Err(invalid("PFS0 name table is too large"));
    }
    let entries = table(source, 16, count, 24, 24)?;
    let names_start = 16 + entries.len() as u64;
    let names = source.bytes(names_start, names_len)?;
    let data = names_start + names_len as u64;
    report.format = "PFS0 / Switch NSP";
    report.confidence = "structural";
    report
        .evidence
        .push(format!("PFS0 container, {count} entries"));
    for bytes in entries.as_chunks::<24>().0 {
        let entry = View::little(bytes);
        let offset = data
            .checked_add(entry.u64(0))
            .ok_or_else(|| invalid("invalid PFS0 entry offset"))?;
        let len = entry.u64(8);
        let name_bytes = names
            .get(entry.u32(16) as usize..)
            .and_then(|bytes| {
                bytes
                    .iter()
                    .take(256)
                    .position(|&byte| byte == 0)
                    .map(|end| &bytes[..end])
            })
            .filter(|part| !part.is_empty())
            .ok_or_else(|| invalid("invalid PFS0 entry name"))?;
        source.check(offset, len)?;
        report.regions.push(stored(name(name_bytes), offset, len));
    }
    Ok(())
}

fn switch(report: &mut Report, format: &'static str, evidence: &'static str) {
    report.format = format;
    report.confidence = "structural";
    report.architecture = Some("AArch64");
    report.endian = Some("little");
    report.evidence.push(evidence.to_owned());
}

fn stored(name: String, offset: u64, size: u64) -> Region {
    Region {
        name,
        offset: Some(offset),
        stored_size: size,
        size,
        address: None,
        executable: false,
        compressed: false,
    }
}
