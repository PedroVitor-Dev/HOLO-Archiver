use super::ir::{Address, Binary, Condition, Op, Register as R, Target, Update, Value as V, Width};
use super::{rel, sign};

pub(super) fn decode(pc: u64, word: u32) -> Option<Op> {
    let rt = field(word, 21);
    let ra = field(word, 16);
    let rb = field(word, 11);
    let imm = u64::from(word & 0xffff);
    let extended = word as i16 as i64 as u64;
    let rd = R::Gpr(rt);
    let a = V::gpr(ra);
    let b = V::gpr(rb);
    let a_or_zero = if ra == 0 { V::zero() } else { a };
    let op = word >> 26;
    let xo = (word >> 1) & 1023;
    let link = word & 1 != 0;
    let compare_width = if word & (1 << 21) == 0 {
        Width::Word
    } else {
        Width::Double
    };
    let branch_base = if word & 2 == 0 { pc } else { 0 };

    if word == 0x4e80_0020 {
        return Some(Op::Return { reg: R::Link });
    }
    if word & !1 == 0x4e80_0420 {
        return Some(Op::Jump {
            target: Target::Register(R::Count),
            call: link,
        });
    }
    match op {
        7 => Some(arithmetic(
            rd,
            Binary::Mul,
            a,
            V::Imm(extended),
            Width::Double,
        )),
        14 | 15 => {
            let displacement = if op == 14 { extended } else { extended << 16 };
            Some(arithmetic(
                rd,
                Binary::Add,
                a_or_zero,
                V::Imm(displacement),
                Width::Double,
            ))
        }
        10 | 11 if word & 0x03c0_0000 == 0 => {
            let signed = op == 11;
            Some(Op::ComparePower {
                left: a,
                right: V::Imm(if signed { extended } else { imm }),
                width: compare_width,
                signed,
            })
        }
        16 if !link && ra <= 2 && matches!(rt, 4 | 5 | 12 | 13) => Some(Op::Branch {
            condition: Condition::PowerFlag {
                bit: ra,
                set: rt & 8 != 0,
            },
            target: rel(branch_base, sign(word & 0xfffc, 16)),
        }),
        18 => Some(Op::Jump {
            target: Target::Direct(rel(branch_base, sign(word & 0x03ff_fffc, 26))),
            call: link,
        }),
        24..=27 => Some(arithmetic(
            R::Gpr(ra),
            if op < 26 { Binary::Or } else { Binary::Xor },
            V::gpr(rt),
            V::Imm(if op & 1 == 0 { imm } else { imm << 16 }),
            Width::Double,
        )),
        31 if !link => match xo {
            0 | 32 if word & 0x03c0_0000 == 0 => Some(Op::ComparePower {
                left: a,
                right: b,
                width: compare_width,
                signed: xo == 0,
            }),
            28 => Some(arithmetic(
                R::Gpr(ra),
                Binary::And,
                V::gpr(rt),
                b,
                Width::Double,
            )),
            40 => Some(arithmetic(rd, Binary::Sub, b, a, Width::Double)),
            235 => Some(arithmetic(rd, Binary::Mul, a, b, Width::SignedWord)),
            266 => Some(arithmetic(rd, Binary::Add, a, b, Width::Double)),
            316 => Some(arithmetic(
                R::Gpr(ra),
                Binary::Xor,
                V::gpr(rt),
                b,
                Width::Double,
            )),
            444 => Some(arithmetic(
                R::Gpr(ra),
                Binary::Or,
                V::gpr(rt),
                b,
                Width::Double,
            )),
            339 | 467 => {
                let special = match u16::from(rb) * 32 + u16::from(ra) {
                    8 => R::Link,
                    9 => R::Count,
                    _ => return None,
                };
                let (dst, src) = if xo == 339 {
                    (rd, special)
                } else {
                    (special, rd)
                };
                Some(Op::Set {
                    dst,
                    value: V::Reg(src),
                })
            }
            _ => None,
        },
        32 | 36 | 50 | 54 | 58 | 62 => {
            let load = matches!(op, 32 | 50 | 58);
            let ds = matches!(op, 58 | 62);
            let update = if ds {
                match word & 3 {
                    0 => Update::None,
                    1 if ra != 0 && (!load || ra != rt) => Update::Before,
                    _ => return None,
                }
            } else {
                Update::None
            };
            let reg = if matches!(op, 50 | 54) {
                R::Fpr(rt)
            } else {
                rd
            };
            Some(Op::Transfer {
                load,
                reg,
                pair: None,
                size: if op < 50 { 4 } else { 8 },
                address: Address {
                    base: a_or_zero,
                    displacement: if ds {
                        sign(word & 0xfffc, 16)
                    } else {
                        sign(word & 0xffff, 16)
                    },
                    update,
                },
            })
        }
        63 if !link => {
            let fc = field(word, 6);
            let (op, other) = match xo & 31 {
                21 if fc == 0 => (Binary::Add, rb),
                20 if fc == 0 => (Binary::Sub, rb),
                25 if rb == 0 => (Binary::Mul, fc),
                _ => return None,
            };
            Some(Op::Float {
                dst: R::Fpr(rt),
                op,
                left: R::Fpr(ra),
                right: R::Fpr(other),
            })
        }
        _ => None,
    }
}

fn field(word: u32, shift: u32) -> u8 {
    ((word >> shift) & 31) as u8
}

fn arithmetic(dst: R, op: Binary, left: V, right: V, width: Width) -> Op {
    Op::Binary {
        dst,
        op,
        left,
        right,
        width,
        flags: false,
    }
}
