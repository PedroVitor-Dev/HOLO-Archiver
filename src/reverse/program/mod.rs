//! Static discovery and code generation for the supported guest instruction subset.

mod arm;
mod emit;
mod image;
mod ir;
mod ppc;

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use serde::Serialize;

use super::lift::Isa;
use super::{argument, invalid, unsupported};
pub(in crate::reverse) use image::{ElfLoad, MemoryImage};
use ir::{Op, Target};

pub(super) const STACK_BASE: u64 = 0x7fff_0000;
pub(super) const STACK_LEN: u64 = 64 * 1024;
const ROOT_RETURN: u64 = u64::MAX - 3;
const MAX_INSTRUCTIONS: usize = 4096;
const MAX_TARGETS: usize = 64;

#[derive(Serialize)]
struct Instruction {
    address: u64,
    encoding: u32,
    op: Op,
}

/// A bounded, statically recovered graph. Runtime-dependent targets are resolved only to its entries.
#[derive(Serialize)]
pub struct Program {
    entry: u64,
    architecture: Isa,
    functions: BTreeSet<u64>,
    block_starts: BTreeSet<u64>,
    direct_calls: usize,
    indirect_calls: usize,
    indirect_jumps: usize,
    image: MemoryImage,
    instructions: Vec<Instruction>,
}

#[derive(Serialize)]
pub struct ProgramReport<'a> {
    pub architecture: &'static str,
    pub entry: u64,
    pub functions: &'a BTreeSet<u64>,
    pub blocks: usize,
    pub instructions: usize,
    pub direct_calls: usize,
    pub indirect_calls: usize,
    pub indirect_jumps: usize,
    pub mapped_segments: usize,
    pub mapped_bytes: usize,
    pub initialized_image_bytes: usize,
}

impl Program {
    pub(super) fn discover(
        entry: u64,
        known_targets: &[u64],
        architecture: Isa,
        image: MemoryImage,
        mut word_at: impl FnMut(u64) -> io::Result<u32>,
    ) -> io::Result<Self> {
        if known_targets.len() > MAX_TARGETS {
            return Err(argument("at most 64 indirect targets can be declared"));
        }
        let mut functions = BTreeSet::from([entry]);
        functions.extend(known_targets);
        let mut pending = functions.clone();
        let mut block_starts = functions.clone();
        let mut visited = BTreeMap::new();
        let mut direct_calls = 0;
        let mut indirect_calls = 0;
        let mut indirect_jumps = 0;

        while let Some(pc) = pending.pop_first() {
            if visited.contains_key(&pc) {
                continue;
            }
            if visited.len() == MAX_INSTRUCTIONS {
                return Err(unsupported(
                    "program exceeds the 4096-instruction discovery limit",
                ));
            }
            if pc >= ROOT_RETURN || !pc.is_multiple_of(4) {
                return Err(invalid(format!("invalid executable address {pc:#x}")));
            }
            let word = word_at(pc)?;
            let op = match architecture {
                Isa::Aarch64 => arm::decode(pc, word),
                Isa::PowerPc => ppc::decode(pc, word),
            }
            .ok_or_else(|| {
                unsupported(format!(
                    "unsupported {} opcode {word:#010x} at {pc:#x}",
                    architecture.name()
                ))
            })?;
            let next = pc + 4;
            match op {
                Op::Branch { target, .. } => {
                    block_starts.extend([target, next]);
                    pending.extend([target, next]);
                }
                Op::Jump { target, call } => {
                    if let Target::Direct(addr) = target {
                        pending.insert(addr);
                        block_starts.insert(addr);
                        if call {
                            functions.insert(addr);
                            direct_calls += 1;
                        }
                    } else if call {
                        indirect_calls += 1;
                    } else {
                        indirect_jumps += 1;
                    }
                    if call {
                        block_starts.insert(next);
                        pending.insert(next);
                    }
                }
                Op::Return { .. } => {}
                _ => {
                    pending.insert(next);
                }
            }
            visited.insert(
                pc,
                Instruction {
                    address: pc,
                    encoding: word,
                    op,
                },
            );
        }
        Ok(Self {
            entry,
            architecture,
            functions,
            block_starts,
            direct_calls,
            indirect_calls,
            indirect_jumps,
            image,
            instructions: visited.into_values().collect(),
        })
    }

    pub fn report(&self) -> ProgramReport<'_> {
        ProgramReport {
            architecture: self.architecture.name(),
            entry: self.entry,
            functions: &self.functions,
            blocks: self.block_starts.len(),
            instructions: self.instructions.len(),
            direct_calls: self.direct_calls,
            indirect_calls: self.indirect_calls,
            indirect_jumps: self.indirect_jumps,
            mapped_segments: self.image.segments.len(),
            mapped_bytes: self.image.mapped_bytes,
            initialized_image_bytes: self.image.initialized_bytes,
        }
    }

    pub fn c_source(&self) -> String {
        emit::source(self)
    }
}

fn sign(bits: u32, width: u32) -> i64 {
    i64::from(((bits << (32 - width)) as i32) >> (32 - width))
}

fn rel(address: u64, displacement: i64) -> u64 {
    address.wrapping_add_signed(displacement)
}
