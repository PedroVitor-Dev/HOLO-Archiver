use super::{Decoded, Effect, Expression, Shift, Value};

pub(super) fn decode(word: u32) -> Option<Decoded> {
    if word == 0x4e800020 {
        return Some(Decoded::new("blr", Effect::Return));
    }
    if word == 0x60000000 {
        return Some(Decoded::new("nop", Effect::Nop));
    }
    let rt = ((word >> 21) & 31) as u8;
    let ra = ((word >> 16) & 31) as u8;
    let rb = ((word >> 11) & 31) as u8;
    let op = word >> 26;
    let signed = word as i16 as i32;

    match op {
        7 | 14 | 15 => {
            let (mnemonic, c_op, value) = match op {
                7 => ("mulli", '*', signed as u32),
                14 => ("addi", '+', signed as u32),
                _ => ("addis", '+', (signed as u32) << 16),
            };
            let left = if op != 7 && ra == 0 {
                Value::Immediate(0)
            } else {
                Value::Register(ra)
            };
            Some(Decoded::assign(
                format!("{mnemonic} r{rt}, r{ra}, {signed}"),
                rt,
                Expression::Binary(left, c_op, Value::Immediate(value)),
            ))
        }
        21 if word & 1 == 0 => {
            let begin = (word >> 6) & 31;
            let end = (word >> 1) & 31;
            let after_begin = u32::MAX >> begin;
            let before_end = u32::MAX << (31 - end);
            let mask = if begin <= end {
                after_begin & before_end
            } else {
                after_begin | before_end
            };
            Some(Decoded::assign(
                format!("rlwinm r{ra}, r{rt}, {rb}, {begin}, {end}"),
                ra,
                Expression::Binary(
                    Value::Shifted(rt, Shift::RotateLeft, rb.into()),
                    '&',
                    Value::Immediate(mask),
                ),
            ))
        }
        24..=27 => {
            let (mnemonic, c_op) = match op {
                24 => ("ori", '|'),
                25 => ("oris", '|'),
                26 => ("xori", '^'),
                _ => ("xoris", '^'),
            };
            let value = word & 0xffff;
            let operand = if op & 1 == 0 { value } else { value << 16 };
            Some(Decoded::assign(
                format!("{mnemonic} r{ra}, r{rt}, {value:#x}"),
                ra,
                Expression::Binary(Value::Register(rt), c_op, Value::Immediate(operand)),
            ))
        }
        31 if word & 1 == 0 => {
            // Includes OE where present, so overflow/record variants fall outside this subset.
            let (mnemonic, op, dst, left, right) = match (word >> 1) & 1023 {
                28 => ("and", '&', ra, rt, rb),
                40 => ("subf", '-', rt, rb, ra),
                235 => ("mullw", '*', rt, ra, rb),
                266 => ("add", '+', rt, ra, rb),
                316 => ("xor", '^', ra, rt, rb),
                444 => ("or", '|', ra, rt, rb),
                _ => return None,
            };
            let (first, second) = if mnemonic == "subf" {
                (right, left)
            } else {
                (left, right)
            };
            Some(Decoded::assign(
                format!("{mnemonic} r{dst}, r{first}, r{second}"),
                dst,
                Expression::Binary(Value::Register(left), op, Value::Register(right)),
            ))
        }
        _ => None,
    }
}
