use std::io;

use super::super::invalid;

const TOP: u64 = 0xffff_ffff;
const HALF: u64 = 1 << 31;
const QUARTER: u64 = 1 << 30;
const THREE_QUARTERS: u64 = 3 * QUARTER;
const RESCALE: u16 = 4096;

pub(super) trait Predictor {
    fn counts(&self) -> [u16; 2];
    fn observe(&mut self, bit: bool);
}

pub(super) struct BytePredictor {
    counts: Vec<[u16; 2]>,
    previous: usize,
    prefix: usize,
}

impl BytePredictor {
    pub(super) fn new() -> Self {
        Self {
            counts: vec![[1, 1]; 257 * 256],
            previous: 256,
            prefix: 1,
        }
    }

    fn index(&self) -> usize {
        self.previous * 256 + self.prefix
    }
}

impl Predictor for BytePredictor {
    fn counts(&self) -> [u16; 2] {
        self.counts[self.index()]
    }

    fn observe(&mut self, bit: bool) {
        let index = self.index();
        let counts = &mut self.counts[index];
        counts[usize::from(bit)] += 1;
        if counts[0] + counts[1] >= RESCALE {
            counts[0] = counts[0].div_ceil(2);
            counts[1] = counts[1].div_ceil(2);
        }
        self.prefix = self.prefix * 2 + usize::from(bit);
        if self.prefix >= 256 {
            self.previous = self.prefix - 256;
            self.prefix = 1;
        }
    }
}

/// Predicts what `encode` with a fresh `BytePredictor` can produce, without coding.
///
/// Each binary context starts at counts `[1, 1]` and adds one per observed bit, so a context
/// that sees `k` ones in `m` bits gives that sequence the Laplace probability
/// `k! (m - k)! / (m + 1)!`, whatever their order. Summing over contexts yields the ideal code
/// length exactly, as long as no context reaches `RESCALE` and halves its counts.
pub(super) struct Estimator {
    /// Counts of `(previous byte, byte)`; only `touched` entries are nonzero between calls.
    pairs: Vec<u16>,
    touched: Vec<u32>,
    /// `ln(n!)` for every `n` a context can reach before rescaling.
    log_factorial: Vec<f64>,
}

/// Slack for the coder's integer rounding (under 3 bits for 64 KiB) and its final bit.
const MARGIN_BITS: f64 = 16.0;

impl Estimator {
    pub(super) fn new() -> Self {
        let mut log_factorial = vec![0.0; usize::from(RESCALE) + 1];
        for n in 1..log_factorial.len() {
            log_factorial[n] = log_factorial[n - 1] + (n as f64).ln();
        }
        Self {
            pairs: vec![0; 256 * 256],
            touched: Vec::new(),
            log_factorial,
        }
    }

    /// A lower bound on the length `encode` returns for `data`, header included.
    ///
    /// `None` when a context could rescale, which the exact count does not model.
    pub(super) fn minimum_size(&mut self, data: &[u8]) -> Option<usize> {
        let bits = self.ideal_bits(data)?;
        Some(4 + ((bits - MARGIN_BITS).max(0.0) / 8.0) as usize)
    }

    fn ideal_bits(&mut self, data: &[u8]) -> Option<f64> {
        let Some((&first, rest)) = data.split_first() else {
            return Some(0.0);
        };
        if rest.len() > usize::from(u16::MAX) {
            return None;
        }
        let mut followers = [0_u32; 256];
        let mut previous = usize::from(first);
        for &byte in rest {
            let key = previous * 256 + usize::from(byte);
            if self.pairs[key] == 0 {
                self.touched.push(key as u32);
            }
            self.pairs[key] += 1;
            followers[previous] += 1;
            previous = usize::from(byte);
        }
        // A context with m observations holds m + 2 counts, and halving starts at RESCALE.
        let exact = followers
            .iter()
            .all(|&count| count as usize + 2 < usize::from(RESCALE));
        let mut nats = 0.0;
        if exact {
            // The first byte uses the start context: eight bits at probability one half.
            nats = 8.0 * std::f64::consts::LN_2;
            self.touched.sort_unstable();
            for group in self.touched.chunk_by(|left, right| left >> 8 == right >> 8) {
                for level in 0..8 {
                    let (mut node, mut seen, mut ones) = (usize::MAX, 0, 0);
                    for &key in group {
                        let byte = key as usize & 0xff;
                        if byte >> (8 - level) != node {
                            nats += self.sequence_cost(seen, ones);
                            (node, seen, ones) = (byte >> (8 - level), 0, 0);
                        }
                        let count = usize::from(self.pairs[key as usize]);
                        seen += count;
                        ones += count * (byte >> (7 - level) & 1);
                    }
                    nats += self.sequence_cost(seen, ones);
                }
            }
        }
        for &key in &self.touched {
            self.pairs[key as usize] = 0;
        }
        self.touched.clear();
        exact.then(|| nats / std::f64::consts::LN_2)
    }

    /// `-ln` of the Laplace probability of a binary sequence with `ones` ones in `seen` bits.
    fn sequence_cost(&self, seen: usize, ones: usize) -> f64 {
        let factorial = &self.log_factorial;
        factorial[seen + 1] - factorial[ones] - factorial[seen - ones]
    }
}

struct Interval {
    low: u64,
    high: u64,
}

impl Interval {
    fn new() -> Self {
        Self { low: 0, high: TOP }
    }

    fn split(&self, [zero, one]: [u16; 2]) -> u64 {
        self.low + (self.high - self.low + 1) * u64::from(zero) / u64::from(zero + one)
    }

    fn choose(&mut self, split: u64, bit: bool) {
        if bit {
            self.low = split;
        } else {
            self.high = split - 1;
        }
    }

    fn normalize(&mut self) -> Option<u64> {
        let shift = if self.high < HALF {
            0
        } else if self.low >= HALF {
            HALF
        } else if self.low >= QUARTER && self.high < THREE_QUARTERS {
            QUARTER
        } else {
            return None;
        };
        self.low = (self.low - shift) << 1;
        self.high = ((self.high - shift) << 1) | 1;
        Some(shift)
    }
}

struct BitWriter {
    bytes: Vec<u8>,
    bits: usize,
}

impl BitWriter {
    fn write(&mut self, bit: bool) {
        if self.bits.is_multiple_of(8) {
            self.bytes.push(0);
        }
        if bit {
            *self.bytes.last_mut().unwrap() |= 1 << (7 - self.bits % 8);
        }
        self.bits += 1;
    }

    fn flush_pending(&mut self, bit: bool, pending: &mut usize) {
        self.write(bit);
        for _ in 0..*pending {
            self.write(!bit);
        }
        *pending = 0;
    }
}

pub(super) fn encode(data: &[u8], mut predictor: impl Predictor, limit: usize) -> Option<Vec<u8>> {
    let mut interval = Interval::new();
    let mut output = BitWriter {
        bytes: vec![0; 4],
        bits: 0,
    };
    let mut pending = 0;
    for &byte in data {
        for shift in (0..8).rev() {
            let bit = byte & (1 << shift) != 0;
            interval.choose(interval.split(predictor.counts()), bit);
            while let Some(shift) = interval.normalize() {
                if shift == QUARTER {
                    pending += 1;
                } else {
                    output.flush_pending(shift == HALF, &mut pending);
                }
            }
            predictor.observe(bit);
        }
        if 4 + (output.bits + pending).div_ceil(8) >= limit {
            return None;
        }
    }
    pending += 1;
    output.flush_pending(interval.low >= QUARTER, &mut pending);
    output.bytes[..4].copy_from_slice(&(output.bits as u32).to_le_bytes());
    (output.bytes.len() < limit).then_some(output.bytes)
}

pub(super) fn decode(
    payload: &[u8],
    size: usize,
    mut predictor: impl Predictor,
) -> io::Result<Vec<u8>> {
    let count = payload
        .get(..4)
        .ok_or_else(|| invalid("missing arithmetic bit count"))?;
    let count = u32::from_le_bytes(count.try_into().unwrap()) as usize;
    let bytes = &payload[4..];
    if count < 2
        || bytes.len() != count.div_ceil(8)
        || (!count.is_multiple_of(8) && bytes.last().unwrap() & ((1 << (8 - count % 8)) - 1) != 0)
    {
        return Err(invalid("invalid arithmetic stream length or padding"));
    }
    let mut position = 0;
    let mut read = || {
        let bit = if position < count {
            u64::from((bytes[position / 8] >> (7 - position % 8)) & 1)
        } else {
            0
        };
        position += 1;
        bit
    };
    let mut interval = Interval::new();
    let mut code = (0..32).fold(0, |code, _| (code << 1) | read());
    let mut data = Vec::with_capacity(size);
    for _ in 0..size {
        let mut byte = 0;
        for _ in 0..8 {
            let split = interval.split(predictor.counts());
            let bit = code >= split;
            byte = (byte << 1) | u8::from(bit);
            interval.choose(split, bit);
            while let Some(shift) = interval.normalize() {
                code = ((code - shift) << 1) | read();
            }
            predictor.observe(bit);
        }
        data.push(byte);
    }
    if position != count + 30 {
        return Err(invalid(
            "arithmetic bit count does not match the requested output",
        ));
    }
    Ok(data)
}
