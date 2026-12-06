use super::ir::{Address, Binary, Condition, Op, Register as R, Target, Update, Value as V, Width};
use super::{rel, sign};
use crate::reverse::lift::{self, Effect};

pub(super) fn decode(pc: u64, word: u32) -> Option<Op> {
    let dst = field(word, 0);
    let src = field(word, 5);
    let rhs = field(word, 16);
    let wide = word >> 31 != 0;
    let width = if wide { Width::Double } else { Width::Word };

    match word & 0xffff_fc1f {
        0xd65f_0000 if src < 31 => return Some(Op::Return { reg: R::Gpr(src) }),
        0xd61f_0000 | 0xd63f_0000 if src < 31 => {
            return Some(Op::Jump {
                target: Target::Register(R::Gpr(src)),
                call: word & 0x0020_0000 != 0,
            });
        }
        _ => {}
    }
    if word & 0x7c00_0000 == 0x1400_0000 {
        return Some(Op::Jump {
            target: Target::Direct(rel(pc, sign(word & 0x03ff_ffff, 26) * 4)),
            call: wide,
        });
    }
    if word & 0xff00_0010 == 0x5400_0000 && word & 15 < 14 {
        return Some(Op::Branch {
            condition: Condition::ArmFlags((word & 15) as u8),
            target: rel(pc, sign((word >> 5) & 0x7ffff, 19) * 4),
        });
    }
    if word & 0x7e00_0000 == 0x3400_0000 {
        return Some(Op::Branch {
            condition: Condition::Zero {
                value: V::Reg(wreg(dst)),
                width,
                zero: word & (1 << 24) == 0,
            },
            target: rel(pc, sign((word >> 5) & 0x7ffff, 19) * 4),
        });
    }
    if word & 0x7e00_0000 == 0x3600_0000 {
        return Some(Op::Branch {
            condition: Condition::Bit {
                value: V::Reg(wreg(dst)),
                bit: src | if wide { 32 } else { 0 },
                set: word & (1 << 24) != 0,
            },
            target: rel(pc, sign((word >> 5) & 0x3fff, 14) * 4),
        });
    }
    let adr = word & 0x9f00_0000;
    if matches!(adr, 0x1000_0000 | 0x9000_0000) {
        let delta = sign((((word >> 5) & 0x7ffff) << 2) | ((word >> 29) & 3), 21);
        let value = if adr == 0x1000_0000 {
            rel(pc, delta)
        } else {
            rel(pc & !4095, delta * 4096)
        };
        return Some(Op::Set {
            dst: wreg(dst),
            value: V::Imm(value),
        });
    }

    let add_immediate = word & 0x1f80_0000 == 0x1100_0000;
    let add_register = word & 0x1fe0_fc00 == 0x0b00_0000;
    if add_immediate || add_register {
        let flags = word & (1 << 29) != 0;
        let op = if word & (1 << 30) == 0 {
            Binary::Add
        } else {
            Binary::Sub
        };
        let immediate = ((word >> 10) & 0xfff) << if word & (1 << 22) == 0 { 0 } else { 12 };
        return Some(Op::Binary {
            dst: if add_immediate && !flags {
                R::Gpr(dst)
            } else {
                wreg(dst)
            },
            op,
            left: if add_immediate {
                V::gpr(src)
            } else {
                V::Reg(wreg(src))
            },
            right: if add_immediate {
                V::Imm(immediate.into())
            } else {
                V::Reg(wreg(rhs))
            },
            width,
            flags,
        });
    }
    let opcode = word & 0x7f80_0000;
    if matches!(opcode, 0x1280_0000 | 0x5280_0000 | 0x7280_0000) {
        let shift = ((word >> 21) & 3) * 16;
        if !wide && shift >= 32 {
            return None;
        }
        let value = u64::from((word >> 5) & 0xffff) << shift;
        return Some(match opcode {
            0x7280_0000 => Op::Insert {
                dst: wreg(dst),
                mask: !(0xffffu64 << shift),
                value,
                width,
            },
            0x1280_0000 => Op::Set {
                dst: wreg(dst),
                value: V::Imm(if wide {
                    !value
                } else {
                    u64::from(!(value as u32))
                }),
            },
            _ => Op::Set {
                dst: wreg(dst),
                value: V::Imm(value),
            },
        });
    }
    if wide {
        let op = match word & 0xffe0_fc00 {
            0x8a00_0000 => Some(Binary::And),
            0xaa00_0000 => Some(Binary::Or),
            0xca00_0000 => Some(Binary::Xor),
            _ => None,
        };
        if let Some(op) = op {
            return Some(Op::Binary {
                dst: wreg(dst),
                op,
                left: V::Reg(wreg(src)),
                right: V::Reg(wreg(rhs)),
                width,
                flags: false,
            });
        }
    }

    let unsigned_offset = word & 0x3f80_0000 == 0x3900_0000;
    let signed_offset = word & 0x3fa0_0000 == 0x3800_0000;
    let float_transfer = matches!(word & 0xffc0_0000, 0xfd00_0000 | 0xfd40_0000);
    if unsigned_offset || signed_offset || float_transfer {
        let size = 1 << (word >> 30);
        let (displacement, update) = if signed_offset {
            let update = match (word >> 10) & 3 {
                0 => Update::None,
                1 => Update::After,
                3 => Update::Before,
                _ => return None,
            };
            (sign((word >> 12) & 0x1ff, 9), update)
        } else {
            (
                i64::from((word >> 10) & 0xfff) * i64::from(size),
                Update::None,
            )
        };
        let reg = if float_transfer {
            R::Fpr(dst)
        } else {
            wreg(dst)
        };
        return transfer(word, src, reg, None, size, displacement, update);
    }
    let pair_mode = word & 0xff80_0000;
    if matches!(pair_mode, 0xa900_0000 | 0xa980_0000 | 0xa880_0000) {
        let update = match pair_mode {
            0xa980_0000 => Update::Before,
            0xa880_0000 => Update::After,
            _ => Update::None,
        };
        return transfer(
            word,
            src,
            wreg(dst),
            Some(wreg(field(word, 10))),
            8,
            sign((word >> 15) & 127, 7) * 8,
            update,
        );
    }
    match word & 0xffff_fc00 {
        0x9e66_0000 => {
            return Some(Op::Set {
                dst: wreg(dst),
                value: V::Reg(R::Fpr(src)),
            });
        }
        0x9e67_0000 => {
            return Some(Op::Set {
                dst: R::Fpr(dst),
                value: V::Reg(wreg(src)),
            });
        }
        _ => {}
    }
    let float = match word & 0xffe0_fc00 {
        0x1e60_2800 => Some(Binary::Add),
        0x1e60_3800 => Some(Binary::Sub),
        0x1e60_0800 => Some(Binary::Mul),
        _ => None,
    };
    if let Some(op) = float {
        return Some(Op::Float {
            dst: R::Fpr(dst),
            op,
            left: R::Fpr(src),
            right: R::Fpr(rhs),
        });
    }
    match lift::arm_word(word)?.effect {
        Effect::Assign(dst, expression) => Some(Op::ArmWord {
            dst: wreg(dst),
            expression,
        }),
        Effect::Nop => Some(Op::Nop),
        Effect::Return => Some(Op::Return { reg: R::Gpr(30) }),
    }
}

fn field(word: u32, shift: u32) -> u8 {
    ((word >> shift) & 31) as u8
}

fn wreg(index: u8) -> R {
    if index == 31 { R::Zero } else { R::Gpr(index) }
}

fn transfer(
    word: u32,
    base: u8,
    reg: R,
    pair: Option<R>,
    size: u8,
    displacement: i64,
    update: Update,
) -> Option<Op> {
    let load = word & (1 << 22) != 0;
    let base = R::Gpr(base);
    if (update != Update::None && (reg == base || pair == Some(base)))
        || (load && pair == Some(reg))
    {
        return None;
    }
    Some(Op::Transfer {
        load,
        reg,
        pair,
        size,
        address: Address {
            base: V::Reg(base),
            displacement,
            update,
        },
    })
}
