//! Delta against a similar earlier chunk, with bounded dependency chains (format 0.7, ADR-007).
//!
//! The first and last 64 bytes of each chunk find an earlier chunk that probably shares most of
//! its bytes. The new chunk is then compressed by Zstd with the base's content as a raw
//! dictionary. Each chunk records its depth, the number of bases a reader decodes first. When the
//! best base is already at the depth limit, the chunk starts a new chain, so losing one chunk costs
//! at most the chunks chained behind it. The writer keeps recent base contents within a memory
//! budget; an older base is simply not used.

use std::collections::{HashMap, VecDeque};
use std::io;

/// Codec ID of a delta chunk.
pub(super) const DELTA: u16 = 6;
/// The longest chain of bases a reader decodes before a chunk.
pub(super) const MAX_DEPTH: u8 = 8;
/// Bytes of recent chunk contents the writer keeps as candidate bases.
const BASE_BUDGET: usize = 128 << 20;
/// Earlier chunks remembered per fingerprint.
const BUCKET: usize = 8;
const EDGE: usize = 64;
const DICTIONARY_MAGIC: [u8; 4] = 0xec30_a437_u32.to_le_bytes();

fn edges(data: &[u8]) -> Vec<u64> {
    if data.len() < 2 * EDGE {
        return Vec::new();
    }
    let fingerprint = |bytes: &[u8], salt: u64| {
        let digest = blake3::hash(bytes);
        u64::from_le_bytes(digest.as_bytes()[..8].try_into().unwrap()) ^ salt
    };
    vec![
        fingerprint(&data[..EDGE], 0),
        fingerprint(&data[data.len() - EDGE..], 0x9e37_79b9_7f4a_7c15),
    ]
}

pub(super) struct DeltaEncoder {
    index: HashMap<u64, Vec<usize>>,
    depth: Vec<u8>,
    eligible: Vec<bool>,
    contents: HashMap<usize, Vec<u8>>,
    order: VecDeque<usize>,
    kept: usize,
    compressor: zstd::bulk::Compressor<'static>,
    pub chosen: usize,
}

impl DeltaEncoder {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            index: HashMap::new(),
            depth: Vec::new(),
            eligible: Vec::new(),
            contents: HashMap::new(),
            order: VecDeque::new(),
            kept: 0,
            compressor: zstd::bulk::Compressor::new(3)?,
            chosen: 0,
        })
    }

    fn usable(&self, id: usize) -> bool {
        self.eligible[id] && self.depth[id] < MAX_DEPTH && self.contents.contains_key(&id)
    }

    /// The earlier chunk sharing an edge, the most recent first. A base at the depth limit makes
    /// the new chunk start a chain instead of falling back to an older base.
    fn similar(&self, features: &[u64]) -> Option<usize> {
        features
            .iter()
            .filter_map(|feature| self.index.get(feature).and_then(|ids| ids.last()))
            .copied()
            .max()
            .filter(|&id| self.usable(id))
    }

    /// Encode new chunk `id` against a base when that beats the routed payload of `current` bytes
    /// by at least 1/16 and 32 bytes. Opaque chunks neither use nor become bases.
    pub fn encode(
        &mut self,
        id: usize,
        data: &[u8],
        eligible: bool,
        current: usize,
    ) -> io::Result<Option<(usize, Vec<u8>)>> {
        assert_eq!(id, self.depth.len(), "chunks arrive in ID order");
        self.eligible.push(eligible);
        if !eligible {
            self.depth.push(0);
            return Ok(None);
        }
        let features = edges(data);
        let mut chosen = None;
        if let Some(base) = self.similar(&features) {
            let content = &self.contents[&base];
            if !content.starts_with(&DICTIONARY_MAGIC) {
                self.compressor.set_dictionary(3, content)?;
                let encoded = self.compressor.compress(data)?;
                if encoded.len() + (current / 16).max(32) <= current {
                    chosen = Some((base, encoded));
                }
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
        if depth < MAX_DEPTH {
            self.contents.insert(id, data.to_vec());
            self.order.push_back(id);
            self.kept += data.len();
            while self.kept > BASE_BUDGET {
                let Some(old) = self.order.pop_front() else {
                    break;
                };
                if let Some(content) = self.contents.remove(&old) {
                    self.kept -= content.len();
                }
            }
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
