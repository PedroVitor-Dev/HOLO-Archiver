//! Translation of straight-line, side-effect-free u32(u32, u32) routines.

mod aarch64;
mod powerpc;

use std::fmt::Write;
use std::io;

use super::unsupported;

pub(super) const MAX_BYTES: usize = 96 * 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
pub(super) enum Isa {
    Aarch64,
    PowerPc,
}

impl Isa {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Aarch64 => "AArch64",
            Self::PowerPc => "PowerPC64",
        }
    }

    pub(super) fn args(self) -> (u8, u8) {
        match self {
            Self::Aarch64 => (0, 1),
            Self::PowerPc => (3, 4),
        }
    }

    fn scratch(self, register: u8) -> bool {
        match self {
            Self::Aarch64 => register <= 17,
            Self::PowerPc => matches!(register, 0 | 3..=12),
        }
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub(super) enum Value {
    Register(u8),
    Immediate(u32),
    Shifted(u8, Shift, u32),
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub(super) enum Shift {
    Left,
    Right,
    RotateLeft,
    RotateRight,
}

impl Value {
    fn render(self, read: impl Fn(u8) -> Result<String, String>) -> Result<String, String> {
        match self {
            Self::Register(r) => read(r),
            Self::Immediate(value) => Ok(format!("{value:#010x}u")),
            Self::Shifted(r, shift, amount) => {
                let value = read(r)?;
                if amount == 0 {
                    return Ok(value);
                }
                Ok(match shift {
                    Shift::Left => format!("({value} << {amount}u)"),
                    Shift::Right => format!("({value} >> {amount}u)"),
                    Shift::RotateLeft => {
                        format!("(({value} << {amount}u) | ({value} >> {}u))", 32 - amount)
                    }
                    Shift::RotateRight => {
                        format!("(({value} >> {amount}u) | ({value} << {}u))", 32 - amount)
                    }
                })
            }
        }
    }
}

fn read_register(register: u8, initialized: &[bool; 32]) -> Result<String, String> {
    if initialized[register as usize] {
        Ok(format!("r{register}"))
    } else {
        Err(format!(
            "reads register {register} outside the initialized u32 inputs"
        ))
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub(super) enum Expression {
    Value(Value),
    Binary(Value, char, Value),
    MultiplyAdd(Value, Value, Value, bool),
}

impl Expression {
    fn express(&self, initialized: &[bool; 32]) -> Result<String, String> {
        self.render(|r| read_register(r, initialized))
    }

    pub(super) fn program_c(&self) -> String {
        self.render(|r| Ok(format!("(uint32_t)g.r[{r}]")))
            .expect("guest registers have a concrete representation")
    }

    fn render(&self, read: impl Fn(u8) -> Result<String, String>) -> Result<String, String> {
        let value = |v: Value| v.render(&read);
        Ok(match *self {
            Self::Value(v) => value(v)?,
            Self::Binary(left, op, right) => format!("{} {op} {}", value(left)?, value(right)?),
            Self::MultiplyAdd(a, b, acc, subtract) => {
                let op = if subtract { '-' } else { '+' };
                format!("{} {op} ({} * {})", value(acc)?, value(a)?, value(b)?)
            }
        })
    }
}

pub(super) enum Effect {
    Assign(u8, Expression),
    Return,
    Nop,
}

pub(super) struct Decoded {
    assembly: String,
    pub(super) effect: Effect,
}

pub(super) fn arm_word(word: u32) -> Option<Decoded> {
    aarch64::decode(word)
}

impl Decoded {
    fn assign(assembly: String, destination: u8, expression: Expression) -> Self {
        Self {
            assembly,
            effect: Effect::Assign(destination, expression),
        }
    }

    fn new(assembly: &'static str, effect: Effect) -> Self {
        Self {
            assembly: assembly.to_owned(),
            effect,
        }
    }
}

struct Row {
    address: u64,
    word: u32,
    decoded: Option<Decoded>,
}

pub struct Routine {
    isa: Isa,
    rows: Vec<Row>,
    hash: blake3::Hash,
}

impl Routine {
    pub(super) fn decode(isa: Isa, address: u64, bytes: &[u8]) -> Self {
        let mut rows = Vec::new();
        for (index, &bytes) in bytes.as_chunks::<4>().0.iter().enumerate() {
            let (word, decoded) = match isa {
                Isa::Aarch64 => {
                    let word = u32::from_le_bytes(bytes);
                    (word, aarch64::decode(word))
                }
                Isa::PowerPc => {
                    let word = u32::from_be_bytes(bytes);
                    (word, powerpc::decode(word))
                }
            };
            let stop = decoded
                .as_ref()
                .is_none_or(|d| matches!(d.effect, Effect::Return));
            rows.push(Row {
                address: address + (index * 4) as u64,
                word,
                decoded,
            });
            if stop {
                break;
            }
        }
        let hash = blake3::hash(&bytes[..rows.len() * 4]);
        Self { isa, rows, hash }
    }

    pub fn assembly(&self) -> String {
        let mut listing = String::new();
        for row in &self.rows {
            let disassembly = row
                .decoded
                .as_ref()
                .map(|d| d.assembly.as_str())
                .unwrap_or(".word  ; opcode outside the supported subset");
            writeln!(
                listing,
                "{:016x}  {:08x}  {disassembly}",
                row.address, row.word
            )
            .unwrap();
        }
        if self.rows.last().is_none_or(|row| row.decoded.is_some())
            && !self
                .rows
                .last()
                .and_then(|row| row.decoded.as_ref())
                .is_some_and(|d| matches!(d.effect, Effect::Return))
        {
            listing
                .push_str("; no return found within the executable range and instruction limit\n");
        }
        listing
    }

    /// Emits C only after checking that the entire routine fits the supported calling contract.
    pub fn c_source(&self) -> io::Result<String> {
        let (a, b) = self.isa.args();
        let mut initialized = [false; 32];
        initialized[a as usize] = true;
        initialized[b as usize] = true;
        let mut body = String::new();
        for row in &self.rows {
            let at = |message: &str| unsupported(format!("at {:#x}: {message}", row.address));
            let decoded = row
                .decoded
                .as_ref()
                .ok_or_else(|| at(&format!("unsupported instruction {:#010x}", row.word)))?;
            match &decoded.effect {
                Effect::Nop => {}
                Effect::Assign(dst, expr) => {
                    if !self.isa.scratch(*dst) {
                        return Err(at(
                            "writes a register outside the supported calling contract",
                        ));
                    }
                    let rhs = expr.express(&initialized).map_err(|err| at(&err))?;
                    let register = &mut initialized[*dst as usize];
                    let declaration = if *register { "" } else { "unsigned int " };
                    writeln!(body, "    {declaration}r{dst} = {rhs};").unwrap();
                    *register = true;
                }
                Effect::Return => {
                    return Ok(format!(
                        "/* HOLO Reverse Engine. {} at {:#x}. BLAKE3 {}. */\n\
                         typedef char holo_requires_u32[(sizeof(unsigned int) == 4 && ~0u == 0xffffffffu) ? 1 : -1];\n\
                         unsigned int holo_recompiled_u32(unsigned int r{a}, unsigned int r{b}) {{\n\
                         {}    return r{a};\n}}\n",
                        self.isa.name(),
                        self.rows[0].address,
                        self.hash,
                        body,
                    ));
                }
            }
        }
        Err(unsupported(
            "routine did not return within the executable range and instruction limit",
        ))
    }
}
