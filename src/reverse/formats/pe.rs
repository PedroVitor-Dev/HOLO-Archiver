use std::io;

use super::{View, name, table};
use crate::reverse::{Region, Report, Source, invalid};

pub(super) fn inspect(source: &mut Source, sample: &[u8], report: &mut Report) -> io::Result<()> {
    report.format = "DOS MZ";
    report.confidence = "signature";
    report.evidence.push("MZ signature".to_owned());
    if sample.len() < 64 {
        return Ok(());
    }
    let pe = View::little(sample).offset(0x3c);
    if !(64..=source.len.saturating_sub(4)).contains(&pe) || source.bytes(pe, 4)? != b"PE\0\0" {
        return Ok(());
    }

    let coff = source.bytes(pe + 4, 20)?;
    let h = View::little(&coff);
    let machine = h.u16(0);
    let count = h.u16(2).into();
    let optional_size = usize::from(h.u16(16));
    if !(32..=4096).contains(&optional_size) {
        return Err(invalid("invalid PE optional header size"));
    }
    let bytes = source.bytes(pe + 24, optional_size)?;
    let opt = View::little(&bytes);
    let (format, base, minimum) = match opt.u16(0) {
        0x10b => ("PE32", opt.offset(28), 96),
        0x20b => ("PE32+", opt.u64(24), 112),
        _ => return Err(invalid("unknown PE optional header type")),
    };
    if optional_size < minimum {
        return Err(invalid("truncated PE optional header"));
    }
    report.format = format;
    report.confidence = "structural";
    report.architecture = Some(match machine {
        0x014c => "x86",
        0x01c0 | 0x01c4 => "ARM",
        0x8664 => "x86-64",
        0xaa64 => "AArch64",
        _ => "unknown",
    });
    report.endian = Some("little");
    let entry = opt.offset(16);
    if entry != 0 {
        report.entry_address = Some(
            base.checked_add(entry)
                .ok_or_else(|| invalid("invalid PE entry address"))?,
        );
    }
    report.evidence.push(format!(
        "PE header at {pe:#x}, image base {base:#x}, {count} sections"
    ));

    let sections = table(source, pe + 24 + optional_size as u64, count, 40, 40)?;
    for (index, bytes) in sections.as_chunks::<40>().0.iter().enumerate() {
        let s = View::little(bytes);
        let address = base
            .checked_add(s.offset(12))
            .ok_or_else(|| invalid("invalid PE section address"))?;
        let offset = s.offset(20);
        let stored_size = s.offset(16);
        let size = s.offset(8);
        if stored_size != 0 {
            source.check(offset, stored_size)?;
        }
        let section_name = name(&bytes[..8]);
        report.regions.push(Region {
            name: if section_name.is_empty() {
                format!("section[{index}]")
            } else {
                section_name
            },
            offset: (stored_size != 0).then_some(offset),
            stored_size,
            size: if size == 0 { stored_size } else { size },
            address: Some(address),
            executable: s.u32(36) & 0x20000000 != 0,
            compressed: false,
        });
    }
    Ok(())
}
