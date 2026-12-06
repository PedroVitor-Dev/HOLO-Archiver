use super::{Decoded, Effect, Expression, Shift, Value};

pub(super) fn decode(word: u32) -> Option<Decoded> {
    if word == 0xd65f03c0 {
        return Some(Decoded::new("ret", Effect::Return));
    }
    if word == 0xd503201f {
        return Some(Decoded::new("nop", Effect::Nop));
    }
    let rd = register(word, 0);
    let rn = register(word, 5);
    let rm = register(word, 16);
    let unshifted = word & 0xff800000;
    if matches!(unshifted, 0x11000000 | 0x51000000) {
        if rd == 31 || rn == 31 {
            return None; // These encodings refer to SP, not the zero register.
        }
        let shift = if word & (1 << 22) == 0 { 0 } else { 12 };
        let value = ((word >> 10) & 0xfff) << shift;
        let (mnemonic, op) = if unshifted == 0x11000000 {
            ("add", '+')
        } else {
            ("sub", '-')
        };
        return Some(immediate(mnemonic, op, rd, rn, value));
    }
    if matches!(unshifted, 0x12800000 | 0x52800000) {
        let hw = (word >> 21) & 3;
        if hw > 1 {
            return None;
        }
        let value = ((word >> 5) & 0xffff) << (16 * hw);
        let value = if unshifted == 0x12800000 {
            !value
        } else {
            value
        };
        return Some(Decoded::assign(
            format!("mov {}, #{value:#x}", wname(rd)),
            rd,
            Expression::Value(Value::Immediate(value)),
        ));
    }

    let logical = match word & 0xffc00000 {
        0x12000000 => Some(("and", '&')),
        0x32000000 => Some(("orr", '|')),
        0x52000000 => Some(("eor", '^')),
        _ => None,
    };
    if let Some((mnemonic, op)) = logical {
        if rd == 31 {
            return None;
        }
        let value = bitmask_immediate((word >> 16) & 63, (word >> 10) & 63)?;
        return Some(immediate(mnemonic, op, rd, rn, value));
    }
    if matches!(word & 0xffe00000, 0x1b000000) {
        let ra = register(word, 10);
        let subtract = (word & (1 << 15)) != 0;
        let mnemonic = if subtract { "msub" } else { "madd" };
        return Some(Decoded::assign(
            format!(
                "{mnemonic} {}, {}, {}, {}",
                wname(rd),
                wname(rn),
                wname(rm),
                wname(ra)
            ),
            rd,
            Expression::MultiplyAdd(wvalue(rn), wvalue(rm), wvalue(ra), subtract),
        ));
    }

    let (mnemonic, op) = match word & 0xff200000 {
        0x0b000000 => ("add", '+'),
        0x4b000000 => ("sub", '-'),
        0x0a000000 => ("and", '&'),
        0x2a000000 => ("orr", '|'),
        0x4a000000 => ("eor", '^'),
        _ => return None,
    };
    let amount = (word >> 10) & 63;
    if amount >= 32 {
        return None;
    }
    let (shift, shift_name) = match (word >> 22) & 3 {
        0 => (Shift::Left, "lsl"),
        1 => (Shift::Right, "lsr"),
        3 if !matches!(op, '+' | '-') => (Shift::RotateRight, "ror"),
        _ => return None,
    };
    let right = if rm == 31 {
        wvalue(rm)
    } else {
        Value::Shifted(rm, shift, amount)
    };
    Some(Decoded::assign(
        format!(
            "{mnemonic} {}, {}, {}, {shift_name} #{amount}",
            wname(rd),
            wname(rn),
            wname(rm)
        ),
        rd,
        Expression::Binary(wvalue(rn), op, right),
    ))
}

fn register(word: u32, shift: u32) -> u8 {
    ((word >> shift) & 31) as u8
}

fn wname(r: u8) -> String {
    if r == 31 {
        "wzr".to_owned()
    } else {
        format!("w{r}")
    }
}

fn wvalue(r: u8) -> Value {
    if r == 31 {
        Value::Immediate(0)
    } else {
        Value::Register(r)
    }
}

fn immediate(mnemonic: &str, op: char, rd: u8, rn: u8, value: u32) -> Decoded {
    Decoded::assign(
        format!("{mnemonic} {}, {}, #{value:#x}", wname(rd), wname(rn)),
        rd,
        Expression::Binary(wvalue(rn), op, Value::Immediate(value)),
    )
}

// DecodeBitMasks for a 32-bit logical immediate. N is required to be zero.
fn bitmask_immediate(rotation: u32, size: u32) -> Option<u32> {
    let len = (63 ^ size).checked_ilog2()?;
    if !(1..=5).contains(&len) {
        return None;
    }
    let width = 1 << len;
    let ones = size % width + 1;
    if ones == width {
        return None;
    }
    let rotation = rotation % width;
    let pattern = (1_u64 << ones) - 1;
    let mask = (1_u64 << width) - 1;
    let element = ((pattern >> rotation) | (pattern << (width - rotation))) & mask;
    Some(
        (0..32)
            .step_by(width as usize)
            .fold(0, |out, shift| out | ((element as u32) << shift)),
    )
}
