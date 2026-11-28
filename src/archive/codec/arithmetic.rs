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
