//! Delta against a similar stored chunk, with bounded dependency chains.
//!
//! Fingerprints of each chunk find an earlier chunk that probably shares most of its bytes. The
//! new chunk is then compressed by Zstd with the base's content as a raw dictionary. Each chunk
//! records its depth, the number of bases a reader decodes first. When the best base is already
//! at the depth limit, the chunk starts a new chain, so losing one chunk costs at most the
//! chunks chained behind it.

use std::collections::HashMap;
use std::io;

/// Sampled features per chunk, combined three by three into super-features.
const FEATURES: usize = 12;
/// Chunk IDs kept per fingerprint, most recent last.
const BUCKET: usize = 8;
/// A chunk with fewer sampled positions has no sampled sketch.
const MIN_SAMPLES: usize = 8;
/// Edge fingerprints a candidate must share.
const EDGES_NEEDED: usize = 1;
/// Bytes fingerprinted at each edge of a chunk.
const EDGE: usize = 64;
/// Zstd reads a dictionary that starts with this magic number as a trained dictionary.
const DICTIONARY_MAGIC: [u8; 4] = 0xec30_a437_u32.to_le_bytes();

const fn mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

const GEAR: [u64; 256] = {
    let mut table = [0; 256];
    let mut index = 0;
    while index < 256 {
        table[index] = mix((index as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        index += 1;
    }
    table
};

const SEEDS: [u64; FEATURES] = {
    let mut seeds = [0; FEATURES];
    let mut index = 0;
    while index < FEATURES {
        seeds[index] = mix(0x484f_4c4f_0000 + index as u64);
        index += 1;
    }
    seeds
};

/// Fingerprints of the first and last 64 bytes. A chunk edited in the middle keeps both, since
/// FastCDC cuts where the preceding bytes match and the bytes after a cut are unchanged.
fn edges(data: &[u8]) -> Vec<u64> {
    if data.len() < 2 * EDGE {
        return Vec::new();
    }
    let fold = |bytes: &[u8], seed: u64| {
        bytes
            .as_chunks::<8>()
            .0
            .iter()
            .fold(seed, |hash, word| mix(hash ^ u64::from_le_bytes(*word)))
    };
    vec![
        fold(&data[..EDGE], SEEDS[0]),
        fold(&data[data.len() - EDGE..], SEEDS[1]),
    ]
}

/// Super-features of the content-defined positions where a 64-byte gear hash has six zero top
/// bits. Chunks with sparse edits keep most of those positions, and so most super-features.
fn sampled(data: &[u8]) -> Vec<u64> {
    let mut maxima = [0; FEATURES];
    let mut hash = 0_u64;
    let mut samples = 0;
    for &byte in data {
        hash = (hash << 1).wrapping_add(GEAR[usize::from(byte)]);
        if hash >> 58 == 0 {
            samples += 1;
            for (maximum, seed) in maxima.iter_mut().zip(SEEDS) {
                *maximum = (*maximum).max(mix(hash ^ seed));
            }
        }
    }
    if samples < MIN_SAMPLES {
        return Vec::new();
    }
    maxima
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .map(|(index, [a, b, c])| mix(a ^ b.rotate_left(21) ^ c.rotate_left(42) ^ index as u64))
        .collect()
}

/// Where the delta stage looks for a base.
#[derive(Clone, Copy)]
pub(super) enum Base {
    /// An earlier chunk with the same first or last 64 bytes.
    Edges,
    /// An earlier chunk sharing at least two of four sampled super-features.
    Sampled,
    /// The preceding chunk of the same file, to keep context across chunks like a solid block.
    Previous,
}

#[derive(Clone, Copy)]
pub(super) struct Policy {
    pub base: Base,
    /// The longest chain of bases a reader decodes before a chunk.
    pub max_depth: u8,
}

pub(super) struct DeltaEncoder {
    policy: Policy,
    index: HashMap<u64, Vec<usize>>,
    depth: Vec<u8>,
    /// Whether each chunk may serve as a base.
    eligible: Vec<bool>,
    compressor: zstd::bulk::Compressor<'static>,
    pub trials: usize,
    pub chosen: usize,
    /// Bytes the chosen deltas saved against the routed payloads.
    pub saved: usize,
}

impl DeltaEncoder {
    pub fn new(policy: Policy) -> io::Result<Self> {
        Ok(Self {
            policy,
            index: HashMap::new(),
            depth: Vec::new(),
            eligible: Vec::new(),
            compressor: zstd::bulk::Compressor::new(3)?,
            trials: 0,
            chosen: 0,
            saved: 0,
        })
    }

    pub fn deepest(&self) -> u8 {
        self.depth.iter().copied().max().unwrap_or(0)
    }

    fn usable(&self, id: usize) -> bool {
        self.eligible[id] && self.depth[id] < self.policy.max_depth
    }

    /// The earlier chunk sharing the most fingerprints, at least `needed`, ties going to the most
    /// recent. When that chunk is at the depth limit the new chunk starts a chain instead of
    /// falling back to an older base, which would let one base carry ever more chunks.
    fn similar(&self, features: &[u64], needed: usize) -> Option<usize> {
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for feature in features {
            for &id in self.index.get(feature).into_iter().flatten() {
                *counts.entry(id).or_default() += 1;
            }
        }
        counts
            .into_iter()
            .filter(|&(_, count)| count >= needed)
            .max_by_key(|&(id, count)| (count, id))
            .map(|(id, _)| id)
            .filter(|&id| self.usable(id))
    }

    /// Encode new chunk `id` against a base when that beats the routed payload of `current`
    /// bytes by at least 1/16 and 32 bytes. Opaque chunks neither use nor become bases.
    /// `content` returns the content of an earlier chunk.
    pub fn encode<'a>(
        &mut self,
        id: usize,
        data: &[u8],
        eligible: bool,
        current: usize,
        previous: Option<usize>,
        content: impl Fn(usize) -> &'a [u8],
    ) -> io::Result<Option<(usize, Vec<u8>)>> {
        assert_eq!(id, self.depth.len(), "chunks arrive in ID order");
        self.eligible.push(eligible);
        if !eligible {
            self.depth.push(0);
            return Ok(None);
        }
        let (features, base) = match self.policy.base {
            Base::Edges => {
                let features = edges(data);
                let base = self.similar(&features, EDGES_NEEDED);
                (features, base)
            }
            Base::Sampled => {
                let features = sampled(data);
                let base = self.similar(&features, 2);
                (features, base)
            }
            Base::Previous => (Vec::new(), previous.filter(|&base| self.usable(base))),
        };
        let mut chosen = None;
        if let Some(base) = base
            && !content(base).starts_with(&DICTIONARY_MAGIC)
        {
            self.trials += 1;
            self.compressor.set_dictionary(3, content(base))?;
            let encoded = self.compressor.compress(data)?;
            if encoded.len() + (current / 16).max(32) <= current {
                self.saved += current - encoded.len();
                chosen = Some((base, encoded));
            }
        }
        let depth = chosen.as_ref().map_or(0, |(base, _)| self.depth[*base] + 1);
        self.depth.push(depth);
        for feature in features {
            let bucket = self.index.entry(feature).or_default();
            if bucket.len() == BUCKET {
                bucket.remove(0);
            }
            bucket.push(id);
        }
        self.chosen += usize::from(chosen.is_some());
        Ok(chosen)
    }
}

pub(super) struct DeltaDecoder(zstd::bulk::Decompressor<'static>);

impl DeltaDecoder {
    pub fn new() -> io::Result<Self> {
        let mut decoder = zstd::bulk::Decompressor::new()?;
        // A base and its chunk each have at most 64 KiB.
        decoder.window_log_max(18)?;
        Ok(Self(decoder))
    }

    pub fn decode(&mut self, base: &[u8], payload: &[u8], size: usize) -> io::Result<Vec<u8>> {
        self.0.set_dictionary(base)?;
        self.0.decompress(payload, size)
    }
}
