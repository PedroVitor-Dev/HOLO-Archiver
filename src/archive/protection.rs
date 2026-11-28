use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom, Write};

use super::invalid;
use super::manifest::Chunk;
use crate::{CAPSULE, Identity, MAGIC, decode_packets, parse_capsule, protected_len};

pub(super) const STRIPE: usize = 4;
pub(super) const DRIFT: u64 = 8192;
const MAX_IDENTITIES: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GroupState {
    Intact,
    Recovered,
    Missing,
}

#[derive(Clone, Copy, Debug)]
pub struct GroupHealth {
    pub state: GroupState,
    pub expected: usize,
    pub valid: usize,
    pub duplicates: usize,
}

impl GroupHealth {
    pub fn missing(self) -> usize {
        self.expected - self.valid
    }
}

pub(super) struct Outcome {
    pub bytes: Option<Vec<u8>>,
    pub health: GroupHealth,
}

impl Outcome {
    pub fn required(self, group: &str) -> io::Result<(Vec<u8>, GroupHealth)> {
        let bytes = self.bytes.ok_or_else(|| {
            invalid(format!(
                "{group}: insufficient verified symbols ({} of {}, {} duplicates)",
                self.health.valid, self.health.expected, self.health.duplicates,
            ))
        })?;
        Ok((bytes, self.health))
    }
}

pub(super) fn contiguous(start: u64, size: usize) -> Vec<u64> {
    (0..protected_len(size) / CAPSULE)
        .map(|esi| start + (esi * CAPSULE) as u64)
        .collect()
}

pub(super) fn chunk_positions(chunks: &[Chunk], id: usize, interleaved: bool) -> Vec<u64> {
    let chunk = &chunks[id];
    if !interleaved {
        return contiguous(chunk.offset, chunk.stored);
    }
    let start = id / STRIPE * STRIPE;
    let column = id % STRIPE;
    let stripe = &chunks[start..(start + STRIPE).min(chunks.len())];
    let counts: Vec<_> = stripe
        .iter()
        .map(|chunk| protected_len(chunk.stored) / CAPSULE)
        .collect();
    (0..counts[column])
        .map(|row| {
            let preceding_rows: usize = counts.iter().map(|&count| count.min(row)).sum();
            let preceding_columns = counts[..column]
                .iter()
                .filter(|&&count| count > row)
                .count();
            stripe[0].offset + ((preceding_rows + preceding_columns) * CAPSULE) as u64
        })
        .collect()
}

pub(super) fn write_stripe(mut output: impl Write, frames: &[Vec<u8>]) -> io::Result<()> {
    let rows = frames
        .iter()
        .map(|frame| frame.len() / CAPSULE)
        .max()
        .unwrap_or(0);
    for row in 0..rows {
        for frame in frames {
            if let Some(symbol) = frame.as_chunks::<CAPSULE>().0.get(row) {
                output.write_all(symbol)?;
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct Candidate {
    symbols: HashMap<usize, usize>,
    duplicates: usize,
    drift: u64,
}

pub(super) fn recover(
    source: &mut (impl Read + Seek),
    end: u64,
    positions: &[u64],
    size: usize,
    expected_hash: Option<&[u8; 32]>,
    accept: impl Fn(&[u8]) -> bool,
) -> io::Result<Outcome> {
    let expected = positions.len();
    let mut frame = vec![0; expected * CAPSULE];
    // Contiguous groups and final stripes of one need only one seek.
    if positions[expected - 1] - positions[0] == ((expected - 1) * CAPSULE) as u64 {
        read_available(source, end, positions[0], &mut frame)?;
    } else {
        for (offset, bytes) in positions.iter().zip(frame.as_chunks_mut::<CAPSULE>().0) {
            read_available(source, end, *offset, bytes)?;
        }
    }
    let matches =
        |id: Identity| id.len == size && expected_hash.is_none_or(|hash| *hash == id.digest);
    let mut identity = None;
    let mut packets = Vec::with_capacity(expected);
    for (esi, bytes) in frame.as_chunks::<CAPSULE>().0.iter().enumerate() {
        let Some(capsule) = parse_capsule(bytes) else {
            break;
        };
        if capsule.esi != esi
            || !matches(capsule.identity)
            || *identity.get_or_insert(capsule.identity) != capsule.identity
        {
            break;
        }
        packets.push(capsule.packet);
    }
    if packets.len() == expected
        && let Some(id) = identity
        && let Ok(bytes) = decode_packets(id, packets)
        && accept(&bytes)
    {
        return Ok(Outcome {
            bytes: Some(bytes),
            health: GroupHealth {
                state: GroupState::Intact,
                expected,
                valid: expected,
                duplicates: 0,
            },
        });
    }

    let start = positions[0].saturating_sub(DRIFT);
    let stop = end.min(positions[expected - 1].saturating_add(CAPSULE as u64 + DRIFT));
    let mut window = vec![0; stop.saturating_sub(start) as usize];
    read_available(source, end, start, &mut window)?;
    let mut candidates: HashMap<Identity, Candidate> = HashMap::new();
    for (offset, signature) in window.windows(MAGIC.len()).enumerate() {
        if signature != MAGIC {
            continue;
        }
        let Some(capsule) = window.get(offset..offset + CAPSULE).and_then(parse_capsule) else {
            continue;
        };
        if !matches(capsule.identity) {
            continue;
        }
        let drift = (start + offset as u64).abs_diff(positions[capsule.esi]);
        if drift > DRIFT
            || (candidates.len() == MAX_IDENTITIES && !candidates.contains_key(&capsule.identity))
        {
            continue;
        }
        let entry = candidates.entry(capsule.identity).or_default();
        if entry.symbols.insert(capsule.esi, offset).is_some() {
            entry.duplicates += 1;
        }
        entry.drift += drift;
    }
    let mut candidates: Vec<_> = candidates.into_iter().collect();
    candidates.sort_unstable_by_key(|(id, candidate)| {
        (
            candidate.drift / (candidate.symbols.len() + candidate.duplicates) as u64,
            usize::MAX - candidate.symbols.len(),
            id.digest,
        )
    });
    let mut health = GroupHealth {
        state: GroupState::Missing,
        expected,
        valid: 0,
        duplicates: 0,
    };
    for (id, candidate) in candidates {
        let valid = candidate.symbols.len();
        if valid > health.valid {
            health.valid = valid;
            health.duplicates = candidate.duplicates;
        }
        let mut symbols: Vec<_> = candidate.symbols.into_iter().collect();
        symbols.sort_unstable_by_key(|&(esi, _)| esi);
        let result = decode_packets(
            id,
            symbols.into_iter().map(|(_, offset)| {
                parse_capsule(&window[offset..offset + CAPSULE])
                    .unwrap()
                    .packet
            }),
        );
        if let Ok(bytes) = result
            && accept(&bytes)
        {
            return Ok(Outcome {
                bytes: Some(bytes),
                health: GroupHealth {
                    state: GroupState::Recovered,
                    expected,
                    valid,
                    duplicates: candidate.duplicates,
                },
            });
        }
    }
    Ok(Outcome {
        bytes: None,
        health,
    })
}

fn read_available(
    source: &mut (impl Read + Seek),
    end: u64,
    offset: u64,
    output: &mut [u8],
) -> io::Result<()> {
    let count = (end.saturating_sub(offset)).min(output.len() as u64) as usize;
    if count > 0 {
        source.seek(SeekFrom::Start(offset))?;
        source.read_exact(&mut output[..count])?;
    }
    Ok(())
}
