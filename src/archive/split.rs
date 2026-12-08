//! Format 0.7: source data, metadata and parity in separate regions (ADR-007).
//!
//! `[header 32 B][source region][metadata copy A][parity region][metadata copy B]`
//!
//! The source region holds the chunk payloads back to back, so a healthy read of a chunk is one
//! contiguous read, checked by the chunk's content digest after decoding. Each RaptorQ group covers
//! up to 2 MiB of that region, and its repair symbols sit in the parity region; the protection level
//! sets how many. An integrity map with a truncated BLAKE3 per source and repair symbol tells which
//! symbols survived. The map and a binary manifest with raw digests form the metadata, which is
//! compressed and RaptorQ-coded into self-identifying capsules. Copy A holds the source symbols and
//! two repair symbols, copy B as many other repair symbols, so either copy decodes alone. The header
//! points at copy A and records the archive length. A reader also scans for capsules, and tries the
//! shifts it observes on the metadata when a data symbol fails at its position.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::sync::Arc;

use raptorq::{Decoder, Encoder, EncodingPacket, ObjectTransmissionInformation, PayloadId};

use super::codec::Codec;
use super::manifest::{ArchivedFile, Chunk, Entry, Manifest, check_path};
use super::protection::{GroupHealth, GroupState, Outcome};
use super::recovery::NamedGroup;
use super::semantic::IndexDescriptor;
use super::{CHUNK_MAX, invalid};
use crate::MAX_INPUT;

pub(super) const MAGIC: &[u8; 6] = b"HOLO\x00\x07";
pub(super) mod generations;
const HEADER_LEN: usize = 32;
const SYMBOL: usize = 1024;
/// Bytes of truncated BLAKE3 per symbol in the integrity map.
const MAP: usize = 8;
const META_MAGIC: &[u8; 4] = b"HOLM";
const META_SYMBOL: usize = 1024;
const META_HEAD: usize = 4 + 2 + 2 + 4 + 32;
const META_CAPSULE: usize = META_HEAD + META_SYMBOL + 8;
/// Repair symbols per metadata copy beyond the source count.
const META_SPARE: usize = 2;
/// Shift tolerated around an expected position.
const DRIFT: usize = 8192;
const SCAN: usize = 4 << 20;
/// Payload bytes per RaptorQ group.
const GROUP_LIMIT: usize = 2 << 20;
const METADATA_VERSION: u8 = 1;
/// Limits of the 0.7 manifest, larger than the JSON manifest of 0.5.
pub(super) const MAX_ENTRIES: usize = 1 << 18;
pub(super) const MAX_CHUNKS: usize = 1 << 20;
pub(super) const MAX_REFS: usize = 1 << 22;

/// How much of each group is spent on repair symbols.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Protection {
    /// No repair symbols: damage is detected but not repaired.
    None,
    /// About 10%, ceil(K/10) + 2 repair symbols per group.
    #[default]
    Normal,
    /// About 33%, ceil(K/3) + 4 repair symbols per group, as in format 0.5.
    High,
    /// 0.8 groups use typed, per-file repair requirements.
    Chameleon,
}

impl Protection {
    pub fn parse(name: &str) -> io::Result<Self> {
        match name {
            "none" => Ok(Self::None),
            "normal" => Ok(Self::Normal),
            "high" => Ok(Self::High),
            "chameleon" | "camaleao" => Ok(Self::Chameleon),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "protection must be none, normal, high or chameleon",
            )),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Normal => "normal",
            Self::High => "high",
            Self::Chameleon => "chameleon",
        }
    }

    pub(super) fn geometry(self) -> Geometry {
        let (divisor, extra) = match self {
            Self::None => (0, 0),
            Self::Normal | Self::Chameleon => (10, 2),
            Self::High => (3, 4),
        };
        Geometry {
            group_limit: GROUP_LIMIT,
            divisor,
            extra,
            balanced: true,
            adaptive: self == Self::Chameleon,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Geometry {
    group_limit: usize,
    /// A group of K source symbols gets ceil(K / divisor) + extra repair symbols; 0 means none.
    divisor: usize,
    extra: usize,
    /// Whether a last group under half the limit shares the bytes of the one before evenly.
    balanced: bool,
    adaptive: bool,
}

impl Geometry {
    fn repairs(self, source: usize) -> usize {
        if self.divisor == 0 {
            0
        } else {
            source.div_ceil(self.divisor) + self.extra
        }
    }

    pub(super) fn protection(self) -> Option<Protection> {
        [
            Protection::None,
            Protection::Normal,
            Protection::High,
            Protection::Chameleon,
        ]
        .into_iter()
        .find(|level| level.geometry() == self)
    }
}

#[derive(Clone)]
struct GroupSpan {
    source: Range<usize>,
    parity: Range<usize>,
    k: usize,
    r: usize,
    /// Index of the group's first symbol in the integrity map.
    map: usize,
}

#[derive(Clone)]
struct Regions {
    copy_a: Range<usize>,
    copy_b: Range<usize>,
    groups: Vec<GroupSpan>,
}

impl Regions {
    fn new(lengths: &[usize], geometry: Geometry, capsules: usize) -> Self {
        let mut groups = Vec::with_capacity(lengths.len());
        let mut position = HEADER_LEN;
        let mut map = 0;
        for &length in lengths {
            let k = length.div_ceil(SYMBOL);
            let r = geometry.repairs(k);
            groups.push(GroupSpan {
                source: position..position + length,
                parity: 0..0,
                k,
                r,
                map,
            });
            position += length;
            map += k + r;
        }
        let copy_a = position..position + capsules * META_CAPSULE;
        position = copy_a.end;
        for group in &mut groups {
            group.parity = position..position + group.r * SYMBOL;
            position = group.parity.end;
        }
        let copy_b = position..position + capsules * META_CAPSULE;
        Self {
            copy_a,
            copy_b,
            groups,
        }
    }
}

fn transmission(length: usize, symbol: usize) -> ObjectTransmissionInformation {
    ObjectTransmissionInformation::new(length.max(1) as u64, symbol as u16, 1, 1, 8)
}

/// Truncated BLAKE3 of one symbol, zero-padded like the RaptorQ source symbol.
fn symbol_digest(symbol: &[u8]) -> [u8; MAP] {
    let hash = if symbol.len() == SYMBOL {
        blake3::hash(symbol)
    } else {
        let mut padded = [0; SYMBOL];
        padded[..symbol.len()].copy_from_slice(symbol);
        blake3::hash(&padded)
    };
    hash.as_bytes()[..MAP].try_into().unwrap()
}

/// Group lengths, sealing a group before a payload would cross the limit. When balanced, a last
/// group under half the limit is merged with the one before and split again near the middle, at a
/// chunk boundary: a small group gets few repair symbols, so damage that reaches it costs its files
/// at a much lower share of the archive.
fn group_lengths(stored: &[usize], geometry: Geometry) -> Vec<usize> {
    let limit = geometry.group_limit;
    let mut groups: Vec<(usize, usize)> = Vec::new();
    for &length in stored {
        match groups.last_mut() {
            Some((bytes, chunks)) if *bytes + length <= limit => {
                *bytes += length;
                *chunks += 1;
            }
            _ => groups.push((length, 1)),
        }
    }
    if geometry.balanced
        && let &[.., (first, first_chunks), (last, last_chunks)] = groups.as_slice()
        && last < limit / 2
    {
        let total = first + last;
        let tail = &stored[stored.len() - first_chunks - last_chunks..];
        let mut half = (0, 0);
        for &length in tail {
            if half.1 > 0 && half.0 + length > total / 2 {
                break;
            }
            half = (half.0 + length, half.1 + 1);
        }
        groups.truncate(groups.len() - 2);
        groups.extend([half, (total - half.0, tail.len() - half.1)]);
    }
    groups.into_iter().map(|(bytes, _)| bytes).collect()
}

/// Writes a 0.7 container in one pass. Payloads go straight to the output; the parity of each
/// sealed group waits in a temporary file until the source region and metadata copy A are written.
pub(super) struct SplitWriter<'a> {
    output: BufWriter<&'a mut File>,
    geometry: Geometry,
    parity: BufWriter<File>,
    map: Vec<u8>,
    lengths: Vec<usize>,
    stored: Vec<usize>,
    reusable: Option<ReusableRepairs<'a>>,
    /// The two most recent groups, so the last one can still be balanced against the one before.
    pending: Option<(Vec<u8>, usize)>,
    current: (Vec<u8>, usize),
    written: u64,
}

impl<'a> SplitWriter<'a> {
    pub fn new(output: &'a mut File, protection: Protection) -> io::Result<Self> {
        if protection == Protection::Chameleon {
            return Err(invalid("chameleon protection requires format 0.8"));
        }
        let mut output = BufWriter::with_capacity(1 << 20, output);
        output.write_all(&[0; HEADER_LEN])?;
        Ok(Self {
            output,
            geometry: protection.geometry(),
            parity: BufWriter::new(tempfile::tempfile()?),
            map: Vec::new(),
            lengths: Vec::new(),
            stored: Vec::new(),
            reusable: None,
            pending: None,
            current: (Vec::new(), 0),
            written: HEADER_LEN as u64,
        })
    }

    pub fn reuse_repairs(&mut self, layout: &'a Layout, source: File, length: u64) {
        if layout.generation.is_none()
            && self.geometry == layout.geometry
            && self.geometry.divisor != 0
        {
            self.reusable = Some(ReusableRepairs::new(layout, source, length));
        }
    }

    pub fn add(&mut self, payload: &[u8]) -> io::Result<()> {
        if payload.is_empty() || payload.len() > self.geometry.group_limit {
            return Err(invalid("chunk payload size out of range"));
        }
        self.output.write_all(payload)?;
        self.written += payload.len() as u64;
        self.stored.push(payload.len());
        if self.current.1 > 0 && self.current.0.len() + payload.len() > self.geometry.group_limit {
            let sealed = std::mem::take(&mut self.current);
            if let Some(previous) = self.pending.replace(sealed) {
                self.protect(&previous.0)?;
            }
        }
        self.current.0.extend_from_slice(payload);
        self.current.1 += 1;
        Ok(())
    }

    fn protect(&mut self, data: &[u8]) -> io::Result<()> {
        let _protect = crate::profile::scope(crate::profile::Phase::Protect);
        let k = data.len().div_ceil(SYMBOL);
        let start = self.map.len();
        for symbol in data.chunks(SYMBOL) {
            self.map.extend_from_slice(&symbol_digest(symbol));
        }
        let repairs = self.geometry.repairs(k);
        let reused = match &mut self.reusable {
            Some(reusable) => reusable.find(data, &self.map[start..])?,
            None => None,
        };
        if let Some((digests, parity)) = reused {
            self.map.extend_from_slice(digests);
            self.parity.write_all(&parity)?;
        } else if repairs > 0 {
            let encoder = Encoder::new(data, transmission(data.len(), SYMBOL));
            for packet in encoder.get_block_encoders()[0].repair_packets(0, repairs as u32) {
                self.map.extend_from_slice(&symbol_digest(packet.data()));
                self.parity.write_all(packet.data())?;
            }
        }
        self.lengths.push(data.len());
        Ok(())
    }

    /// Seals the last groups, adds an optional index group and writes metadata and parity.
    pub fn finish(mut self, manifest: &Manifest, index: Option<&[u8]>) -> io::Result<u64> {
        let current = std::mem::take(&mut self.current);
        match self.pending.take() {
            Some(previous)
                if self.geometry.balanced
                    && current.1 > 0
                    && current.0.len() < self.geometry.group_limit / 2 =>
            {
                let mut joined = previous.0;
                joined.extend_from_slice(&current.0);
                let tail = &self.stored[self.stored.len() - previous.1 - current.1..];
                let (mut half, mut count) = (0, 0);
                for &length in tail {
                    if count > 0 && half + length > joined.len() / 2 {
                        break;
                    }
                    half += length;
                    count += 1;
                }
                self.protect(&joined[..half])?;
                self.protect(&joined[half..])?;
            }
            Some(previous) => {
                self.protect(&previous.0)?;
                if current.1 > 0 {
                    self.protect(&current.0)?;
                }
            }
            None if current.1 > 0 => self.protect(&current.0)?,
            None => {}
        }
        debug_assert_eq!(self.lengths, group_lengths(&self.stored, self.geometry));
        if let Some(index) = index {
            self.output.write_all(index)?;
            self.written += index.len() as u64;
            self.protect(index)?;
        }
        let metadata = encode_metadata(manifest, self.geometry, &self.lengths, &self.map, index)?;
        let (copy_a, copy_b) = capsules(&metadata);
        let copy_a_start = self.written;
        self.output.write_all(&copy_a)?;
        let mut parity = self
            .parity
            .into_inner()
            .map_err(|error| error.into_error())?;
        parity.seek(SeekFrom::Start(0))?;
        let parity_bytes = io::copy(&mut parity, &mut self.output)?;
        self.output.write_all(&copy_b)?;
        let length = copy_a_start + (copy_a.len() + copy_b.len()) as u64 + parity_bytes;
        let mut header = [0; HEADER_LEN];
        header[..6].copy_from_slice(MAGIC);
        header[8..16].copy_from_slice(&copy_a_start.to_le_bytes());
        header[16..24].copy_from_slice(&length.to_le_bytes());
        let check = blake3::hash(&header[..24]);
        header[24..32].copy_from_slice(&check.as_bytes()[..8]);
        let output = self
            .output
            .into_inner()
            .map_err(|error| error.into_error())?;
        output.seek(SeekFrom::Start(0))?;
        output.write_all(&header)?;
        output.seek(SeekFrom::End(0))?;
        Ok(length)
    }
}

struct ReusableRepairs<'a> {
    layout: &'a Layout,
    source: File,
    groups: HashMap<(usize, blake3::Hash), usize>,
    source_bytes: Vec<u8>,
}

impl<'a> ReusableRepairs<'a> {
    fn new(layout: &'a Layout, source: File, length: u64) -> Self {
        let groups = layout
            .regions
            .groups
            .iter()
            .enumerate()
            .filter(|(_, span)| span.parity.end as u64 <= length)
            .map(|(id, span)| {
                let digests = &layout.map[span.map * MAP..(span.map + span.k) * MAP];
                ((span.source.len(), blake3::hash(digests)), id)
            })
            .collect();
        Self {
            layout,
            source,
            groups,
            source_bytes: Vec::new(),
        }
    }

    fn find(&mut self, data: &[u8], digests: &[u8]) -> io::Result<Option<(&'a [u8], Vec<u8>)>> {
        let key = (data.len(), blake3::hash(digests));
        let Some(&id) = self.groups.get(&key) else {
            return Ok(None);
        };
        let span = &self.layout.regions.groups[id];
        // Check the exact source bytes before copying their repair symbols.
        self.source_bytes.resize(span.source.len(), 0);
        self.source
            .seek(SeekFrom::Start(span.source.start as u64))?;
        self.source.read_exact(&mut self.source_bytes)?;
        if self.source_bytes != data {
            return Ok(None);
        }
        let expected =
            &self.layout.map[(span.map + span.k) * MAP..(span.map + span.k + span.r) * MAP];
        self.source
            .seek(SeekFrom::Start(span.parity.start as u64))?;
        let mut bytes = vec![0; span.parity.len()];
        self.source.read_exact(&mut bytes)?;
        let intact = bytes
            .as_chunks::<SYMBOL>()
            .0
            .iter()
            .zip(expected.as_chunks::<MAP>().0)
            .all(|(symbol, digest)| symbol_digest(symbol) == *digest);
        Ok(intact.then_some((expected, bytes)))
    }
}

fn put(output: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        output.push(value as u8 | 0x80);
        value >>= 7;
    }
    output.push(value as u8);
}

fn zigzag(value: i64) -> u64 {
    ((value << 1) ^ (value >> 63)) as u64
}

fn unzigzag(value: u64) -> i64 {
    (value >> 1) as i64 ^ -((value & 1) as i64)
}

fn digest_bytes(hex: &str) -> io::Result<[u8; 32]> {
    blake3::Hash::from_hex(hex)
        .map(|hash| *hash.as_bytes())
        .map_err(|_| invalid("invalid digest"))
}

fn codec_id(codec: Codec) -> io::Result<u16> {
    match codec {
        Codec::Id(id) => Ok(id),
        Codec::Legacy(_) => Err(invalid("format 0.7 stores codec IDs only")),
    }
}

/// The binary manifest and the integrity map, compressed. Structure first, then raw digests.
fn encode_metadata(
    manifest: &Manifest,
    geometry: Geometry,
    lengths: &[usize],
    map: &[u8],
    index: Option<&[u8]>,
) -> io::Result<Vec<u8>> {
    let flags = u8::from(manifest.folder)
        | u8::from(manifest.dictionary.is_some()) << 1
        | u8::from(index.is_some()) << 2;
    let mut output = vec![METADATA_VERSION, flags];
    for value in [geometry.group_limit, geometry.divisor, geometry.extra] {
        put(&mut output, value as u64);
    }
    put(&mut output, u64::from(geometry.balanced));
    put(&mut output, lengths.len() as u64);
    for &length in lengths {
        put(&mut output, length as u64);
    }
    put(&mut output, manifest.chunks.len() as u64);
    for (id, chunk) in manifest.chunks.iter().enumerate() {
        put(&mut output, chunk.stored as u64);
        put(&mut output, chunk.size as u64);
        put(&mut output, u64::from(codec_id(chunk.codec)?));
        put(&mut output, chunk.base.map_or(0, |base| (id - base) as u64));
    }
    put(&mut output, manifest.entries.len() as u64);
    let mut previous: &[u8] = &[];
    for entry in &manifest.entries {
        let path = entry.path.as_bytes();
        let shared = previous
            .iter()
            .zip(path)
            .take_while(|(left, right)| left == right)
            .count();
        put(&mut output, shared as u64);
        put(&mut output, (path.len() - shared) as u64);
        output.extend_from_slice(&path[shared..]);
        previous = path;
        let Some(file) = &entry.file else {
            put(&mut output, 0);
            continue;
        };
        put(&mut output, file.chunks.len() as u64 + 1);
        let mut next = 0;
        for &id in &file.chunks {
            put(&mut output, zigzag(id as i64 - next));
            next = id as i64 + 1;
        }
    }
    if let Some(digest) = &manifest.dictionary {
        output.extend_from_slice(&digest_bytes(digest)?);
    }
    if let Some(index) = index {
        put(&mut output, index.len() as u64);
        output.extend_from_slice(blake3::hash(index).as_bytes());
    }
    for chunk in &manifest.chunks {
        output.extend_from_slice(&digest_bytes(&chunk.hash)?);
    }
    for file in manifest
        .entries
        .iter()
        .filter_map(|entry| entry.file.as_ref())
    {
        if file.chunks.len() > 1 {
            output.extend_from_slice(&digest_bytes(&file.hash)?);
        }
    }
    output.extend_from_slice(map);
    zstd::bulk::compress(&output, 9)
}

struct Metadata {
    geometry: Geometry,
    lengths: Vec<usize>,
    manifest: Manifest,
    index: Option<IndexDescriptor>,
    map: Vec<u8>,
}

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> io::Result<&'a [u8]> {
        let (head, tail) = self
            .0
            .split_at_checked(count)
            .ok_or_else(|| invalid("truncated archive metadata"))?;
        self.0 = tail;
        Ok(head)
    }

    fn get(&mut self) -> io::Result<u64> {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.take(1)?[0];
            value |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Ok(value);
            }
        }
        Err(invalid("invalid varint in archive metadata"))
    }

    fn size(&mut self, limit: usize) -> io::Result<usize> {
        usize::try_from(self.get()?)
            .ok()
            .filter(|&value| value <= limit)
            .ok_or_else(|| invalid("archive metadata value out of range"))
    }

    fn hex(&mut self) -> io::Result<String> {
        let bytes: [u8; 32] = self.take(32)?.try_into().unwrap();
        Ok(blake3::Hash::from_bytes(bytes).to_hex().to_string())
    }
}

fn decode_metadata(compressed: &[u8]) -> io::Result<Metadata> {
    let mut raw = Vec::new();
    zstd::stream::Decoder::new(compressed)?
        .take(256 << 20)
        .read_to_end(&mut raw)?;
    let mut bytes = Bytes(&raw);
    if bytes.take(1)? != [METADATA_VERSION] {
        return Err(invalid("unknown archive metadata version"));
    }
    let flags = bytes.take(1)?[0];
    if flags & !0b111 != 0 {
        return Err(invalid("unknown archive metadata flags"));
    }
    let geometry = Geometry {
        group_limit: bytes.size(GROUP_LIMIT)?,
        divisor: bytes.size(1 << 16)?,
        extra: bytes.size(1 << 16)?,
        balanced: bytes.size(1)? == 1,
        adaptive: false,
    };
    if geometry.group_limit < CHUNK_MAX * 2 {
        return Err(invalid("archive group limit out of range"));
    }
    let lengths = (0..bytes.size(1 << 24)?)
        .map(|_| bytes.size(geometry.group_limit))
        .collect::<io::Result<Vec<_>>>()?;
    let count = bytes.size(MAX_CHUNKS)?;
    let mut chunks = Vec::with_capacity(count);
    for id in 0..count {
        let stored = bytes.size(geometry.group_limit)?;
        let size = bytes.size(CHUNK_MAX)?;
        let codec = u16::try_from(bytes.get()?).map_err(|_| invalid("invalid codec"))?;
        let back = bytes.size(id)?;
        if stored == 0 || size == 0 {
            return Err(invalid("invalid chunk table"));
        }
        chunks.push(Chunk {
            offset: 0,
            stored,
            size,
            codec: Codec::Id(codec),
            hash: String::new(),
            payload_hash: None,
            base: (back > 0).then(|| id - back),
        });
    }
    let mut entries: Vec<Entry> = Vec::new();
    let mut previous = Vec::new();
    let mut refs = 0;
    for _ in 0..bytes.size(MAX_ENTRIES)? {
        let shared = bytes.size(previous.len())?;
        let suffix = bytes.size(1024)?;
        previous.truncate(shared);
        previous.extend_from_slice(bytes.take(suffix)?);
        let path = String::from_utf8(previous.clone()).map_err(|_| invalid("invalid path"))?;
        check_path(&path)?;
        let file = match bytes.size(MAX_REFS)? {
            0 => None,
            count_plus_one => {
                let mut ids = Vec::with_capacity(count_plus_one - 1);
                let mut next = 0_i64;
                for _ in 1..count_plus_one {
                    let id = next + unzigzag(bytes.get()?);
                    let id = usize::try_from(id)
                        .ok()
                        .filter(|&id| id < count)
                        .ok_or_else(|| invalid("unknown chunk reference"))?;
                    ids.push(id);
                    next = id as i64 + 1;
                }
                refs += ids.len();
                if refs > MAX_REFS {
                    return Err(invalid("too many chunk references"));
                }
                Some(ArchivedFile {
                    size: ids.iter().map(|&id| chunks[id].size as u64).sum(),
                    hash: String::new(),
                    chunks: ids,
                })
            }
        };
        entries.push(Entry { path, file });
    }
    let dictionary = if flags & 0b10 != 0 {
        Some(bytes.hex()?)
    } else {
        None
    };
    let index = if flags & 0b100 != 0 {
        let size = bytes.size(MAX_INPUT)?;
        let digest = bytes.hex()?;
        let descriptor = IndexDescriptor::new(size, digest);
        if !descriptor.valid() {
            return Err(invalid("invalid semantic index descriptor"));
        }
        Some(descriptor)
    } else {
        None
    };
    for chunk in &mut chunks {
        chunk.hash = bytes.hex()?;
    }
    for file in entries.iter_mut().filter_map(|entry| entry.file.as_mut()) {
        file.hash = match file.chunks.as_slice() {
            [] => blake3::hash(b"").to_hex().to_string(),
            [id] => chunks[*id].hash.clone(),
            _ => bytes.hex()?,
        };
    }
    let symbols: usize = lengths
        .iter()
        .map(|&length| {
            let k = length.div_ceil(SYMBOL);
            k + geometry.repairs(k)
        })
        .sum();
    let map = bytes.take(symbols * MAP)?.to_vec();
    let folder = flags & 1 != 0;
    if !bytes.0.is_empty()
        || (!folder && !matches!(entries.as_slice(), [entry] if entry.file.is_some()))
    {
        return Err(invalid("unexpected archive metadata layout"));
    }
    let stored: Vec<_> = chunks.iter().map(|chunk| chunk.stored).collect();
    let data_groups = lengths.len() - usize::from(index.is_some());
    if group_lengths(&stored, geometry) != lengths[..data_groups]
        || index
            .as_ref()
            .is_some_and(|index| lengths.last() != Some(&index.size))
    {
        return Err(invalid("groups do not match the chunk table"));
    }
    check_order(&chunks, &entries)?;
    Ok(Metadata {
        geometry,
        lengths,
        manifest: Manifest {
            folder,
            chunks,
            entries,
            dictionary,
            protection_groups: None,
            index: None,
        },
        index,
        map,
    })
}

/// Paths sorted by components with their parents present, chunks in first-use order, and delta
/// bases earlier than their chunks and shallow enough.
fn check_order(chunks: &[Chunk], entries: &[Entry]) -> io::Result<()> {
    let mut seen = HashMap::new();
    let mut previous: Option<&str> = None;
    let mut next_chunk = 0;
    for entry in entries {
        if previous.is_some_and(|prev| !prev.split('/').cmp(entry.path.split('/')).is_lt()) {
            return Err(invalid("colliding or unordered archive paths"));
        }
        previous = Some(&entry.path);
        if let Some((parent, _)) = entry.path.rsplit_once('/')
            && seen.get(parent) != Some(&true)
        {
            return Err(invalid(
                "missing parent directory or file/directory conflict",
            ));
        }
        seen.insert(entry.path.as_str(), entry.file.is_none());
        for &id in entry.file.iter().flat_map(|file| &file.chunks) {
            if id > next_chunk {
                return Err(invalid("chunks are out of first-use order"));
            }
            if id == next_chunk {
                next_chunk += 1;
            }
        }
    }
    if next_chunk != chunks.len() {
        return Err(invalid("unreferenced chunks"));
    }
    let mut depth = vec![0_u8; chunks.len()];
    for (id, chunk) in chunks.iter().enumerate() {
        if let Some(base) = chunk.base {
            depth[id] = depth[base] + 1;
            if !matches!(chunk.codec, Codec::Id(super::delta::DELTA))
                || depth[id] > super::delta::MAX_DEPTH
            {
                return Err(invalid("invalid delta chain"));
            }
        } else if matches!(chunk.codec, Codec::Id(super::delta::DELTA)) {
            return Err(invalid("delta chunk without a base"));
        }
    }
    Ok(())
}

/// The metadata as capsules: copy A with ESIs below N, copy B with the rest.
fn capsules(blob: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let k = blob.len().div_ceil(META_SYMBOL);
    let per_copy = k + META_SPARE;
    let encoder = Encoder::new(blob, transmission(blob.len(), META_SYMBOL));
    let block = &encoder.get_block_encoders()[0];
    let mut packets = block.source_packets();
    packets.extend(block.repair_packets(0, (2 * per_copy - k) as u32));
    let digest = blake3::hash(blob);
    let (mut first, mut second) = (Vec::new(), Vec::new());
    for packet in packets {
        let esi = packet.payload_id().encoding_symbol_id() as usize;
        let copy = if esi < per_copy {
            &mut first
        } else {
            &mut second
        };
        let start = copy.len();
        copy.extend_from_slice(META_MAGIC);
        copy.extend_from_slice(&(esi as u16).to_le_bytes());
        copy.extend_from_slice(&(k as u16).to_le_bytes());
        copy.extend_from_slice(&(blob.len() as u32).to_le_bytes());
        copy.extend_from_slice(digest.as_bytes());
        copy.extend_from_slice(packet.data());
        let check = blake3::hash(&copy[start..]);
        copy.extend_from_slice(&check.as_bytes()[..8]);
    }
    (first, second)
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct Identity {
    k: usize,
    length: usize,
    digest: [u8; 32],
}

struct Capsule<'a> {
    identity: Identity,
    esi: usize,
    symbol: &'a [u8],
}

fn parse_capsule(bytes: &[u8]) -> Option<Capsule<'_>> {
    let bytes = bytes.get(..META_CAPSULE)?;
    let (body, check) = bytes.split_at(META_CAPSULE - 8);
    if !bytes.starts_with(META_MAGIC) || blake3::hash(body).as_bytes()[..8] != *check {
        return None;
    }
    let esi = usize::from(u16::from_le_bytes(bytes[4..6].try_into().unwrap()));
    let k = usize::from(u16::from_le_bytes(bytes[6..8].try_into().unwrap()));
    let length = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    (k > 0 && k == length.div_ceil(META_SYMBOL) && esi < 2 * (k + META_SPARE)).then(|| Capsule {
        identity: Identity {
            k,
            length,
            digest: bytes[12..44].try_into().unwrap(),
        },
        esi,
        symbol: &bytes[META_HEAD..META_HEAD + META_SYMBOL],
    })
}

/// Metadata capsules found so far, by identity: each ESI's symbol and file offset.
#[derive(Default)]
struct Found(HashMap<Identity, HashMap<usize, (Vec<u8>, usize)>>);

impl Found {
    fn scan(&mut self, window: &[u8], base: usize) {
        let mut offset = 0;
        while let Some(next) = window
            .get(offset..)
            .and_then(|rest| rest.windows(META_MAGIC.len()).position(|w| w == META_MAGIC))
        {
            offset += next;
            match parse_capsule(&window[offset..]) {
                Some(capsule) => {
                    self.0
                        .entry(capsule.identity)
                        .or_default()
                        .entry(capsule.esi)
                        .or_insert_with(|| (capsule.symbol.to_vec(), base + offset));
                    offset += META_CAPSULE;
                }
                None => offset += 1,
            }
        }
    }

    /// Scan a copy expected at `start`, first a probe to learn its size, then all of it.
    fn scan_copy(
        &mut self,
        source: &mut (impl Read + Seek),
        end: usize,
        start: i64,
    ) -> io::Result<()> {
        let from = start - DRIFT as i64;
        let first = from.max(0) as usize;
        let skip = (first as i64 - from) as usize;
        let probe = 2 * DRIFT + META_CAPSULE;
        let bytes = read_at(source, end, from, probe)?;
        self.scan(bytes.get(skip..).unwrap_or_default(), first);
        if let Some(per_copy) = self.per_copy() {
            let span = per_copy * META_CAPSULE + 2 * DRIFT;
            if span > probe {
                let bytes = read_at(source, end, from, span)?;
                self.scan(bytes.get(skip..).unwrap_or_default(), first);
            }
        }
        Ok(())
    }

    fn per_copy(&self) -> Option<usize> {
        self.0
            .iter()
            .max_by_key(|(_, symbols)| symbols.len())
            .map(|(identity, _)| identity.k + META_SPARE)
    }

    /// The metadata blob of the first identity that decodes to its digest, with its capsules.
    fn decode(&self) -> Option<(Vec<u8>, Identity)> {
        let mut identities: Vec<_> = self.0.iter().collect();
        identities.sort_by_key(|(_, symbols)| usize::MAX - symbols.len());
        for (&identity, symbols) in identities {
            if symbols.len() < identity.k {
                continue;
            }
            let blob = if (0..identity.k).all(|esi| symbols.contains_key(&esi)) {
                Some(
                    (0..identity.k)
                        .flat_map(|esi| symbols[&esi].0.iter().copied())
                        .collect::<Vec<u8>>(),
                )
            } else {
                let mut decoder = Decoder::new(transmission(identity.length, META_SYMBOL));
                let mut ordered: Vec<_> = symbols.iter().collect();
                ordered.sort_by_key(|(esi, _)| **esi);
                ordered.into_iter().find_map(|(&esi, (symbol, _))| {
                    decoder.decode(EncodingPacket::new(
                        PayloadId::new(0, esi as u32),
                        symbol.clone(),
                    ))
                })
            };
            if let Some(mut blob) = blob {
                blob.truncate(identity.length);
                if blake3::hash(&blob).as_bytes() == &identity.digest {
                    return Some((blob, identity));
                }
            }
        }
        None
    }
}

/// `length` bytes at a possibly negative or out-of-range position, zero where unavailable.
fn read_at(
    source: &mut (impl Read + Seek),
    end: usize,
    position: i64,
    length: usize,
) -> io::Result<Vec<u8>> {
    let mut output = vec![0; length];
    let start = position.max(0) as usize;
    let skip = (start as i64 - position) as usize;
    if skip < length && start < end {
        let count = (length - skip).min(end - start);
        source.seek(SeekFrom::Start(start as u64))?;
        source.read_exact(&mut output[skip..skip + count])?;
    }
    Ok(output)
}

fn parse_header(bytes: &[u8]) -> Option<(usize, usize)> {
    let mut body: [u8; 24] = bytes.get(..24)?.try_into().ok()?;
    if body.starts_with(generations::MAGIC) {
        body[5] = MAGIC[5];
    }
    (bytes.len() == HEADER_LEN
        && body.starts_with(MAGIC)
        && blake3::hash(&body).as_bytes()[..8] == bytes[24..32])
        .then(|| {
            (
                u64::from_le_bytes(bytes[8..16].try_into().unwrap()) as usize,
                u64::from_le_bytes(bytes[16..24].try_into().unwrap()) as usize,
            )
        })
}

/// Where the compressed chunks and repair symbols of an opened split archive are.
#[derive(Clone)]
pub(super) struct Layout {
    regions: Regions,
    location: Vec<(usize, usize)>,
    map: Arc<[u8]>,
    /// Shifts to try for data symbols, no shift first.
    drifts: Vec<i64>,
    pub geometry: Geometry,
    pub index: Option<IndexDescriptor>,
    /// Whether each chunk serves as a delta base, so readers keep its content.
    pub bases: Vec<bool>,
    pub(super) generation: Option<generations::Layout>,
}

#[derive(Clone)]
pub(super) struct Opened {
    pub layout: Layout,
    pub manifest: Manifest,
    pub header_intact: bool,
    pub metadata: NamedGroup,
}

/// Whether the source looks like a 0.7 archive: its header, or a metadata capsule at the end.
pub(super) fn detect(source: &mut (impl Read + Seek), end: u64) -> io::Result<bool> {
    let end = usize::try_from(end).map_err(|_| invalid("archive too large"))?;
    if read_at(source, end, 0, MAGIC.len())? == MAGIC {
        return Ok(true);
    }
    let tail = (META_CAPSULE + DRIFT).min(end);
    let mut found = Found::default();
    found.scan(
        &read_at(source, end, (end - tail) as i64, tail)?,
        end - tail,
    );
    Ok(!found.0.is_empty())
}

pub(super) fn open(source: &mut (impl Read + Seek), end: u64) -> io::Result<Opened> {
    let end = usize::try_from(end).map_err(|_| invalid("archive too large"))?;
    let header = parse_header(&read_at(source, end, 0, HEADER_LEN)?);
    let mut found = Found::default();
    if let Some((copy_a, _)) = header {
        found.scan_copy(source, end, copy_a as i64)?;
    }
    let mut decoded = found.decode();
    if decoded.is_none() {
        // Copy B ends the archive. One capsule tells how long a copy is.
        let tail = (16 * META_CAPSULE + DRIFT).min(end);
        found.scan(
            &read_at(source, end, (end - tail) as i64, tail)?,
            end - tail,
        );
        if let Some(per_copy) = found.per_copy() {
            let span = (per_copy * META_CAPSULE + DRIFT).min(end);
            found.scan(
                &read_at(source, end, (end - span) as i64, span)?,
                end - span,
            );
        }
        decoded = found.decode();
    }
    if decoded.is_none()
        && let Some((copy_a, length)) = header
        && length != end
    {
        // A shift before copy A moves it by the length difference.
        found.scan_copy(source, end, copy_a as i64 + end as i64 - length as i64)?;
        decoded = found.decode();
    }
    if decoded.is_none() {
        for start in (0..end).step_by(SCAN) {
            let length = (SCAN + META_CAPSULE).min(end - start);
            found.scan(&read_at(source, end, start as i64, length)?, start);
        }
        decoded = found.decode();
    }
    let (blob, identity) = decoded.ok_or_else(|| invalid("archive metadata is unrecoverable"))?;
    let metadata = decode_metadata(&blob)?;
    let per_copy = identity.k + META_SPARE;
    let regions = Regions::new(&metadata.lengths, metadata.geometry, per_copy);
    // Health covers both copies, so look at the one the decoding did not need.
    for copy in [regions.copy_a.clone(), regions.copy_b.clone()] {
        found.scan(
            &read_at(source, end, copy.start as i64, copy.len())?,
            copy.start,
        );
    }
    let capsules = &found.0[&identity];
    let mut drifts = vec![0, end as i64 - regions.copy_b.end as i64];
    let mut aligned = 0;
    for (&esi, &(_, offset)) in capsules {
        let expected = if esi < per_copy {
            regions.copy_a.start + esi * META_CAPSULE
        } else {
            regions.copy_b.start + (esi - per_copy) * META_CAPSULE
        };
        aligned += usize::from(offset == expected);
        drifts.push(offset as i64 - expected as i64);
    }
    let mut distinct = Vec::new();
    for drift in drifts {
        if !distinct.contains(&drift) {
            distinct.push(drift);
        }
    }
    let mut location = Vec::with_capacity(metadata.manifest.chunks.len());
    let (mut group, mut offset) = (0, 0);
    for chunk in &metadata.manifest.chunks {
        if offset > 0 && offset + chunk.stored > metadata.lengths[group] {
            group += 1;
            offset = 0;
        }
        location.push((group, offset));
        offset += chunk.stored;
    }
    let mut bases = vec![false; metadata.manifest.chunks.len()];
    for base in metadata
        .manifest
        .chunks
        .iter()
        .filter_map(|chunk| chunk.base)
    {
        bases[base] = true;
    }
    let expected = 2 * per_copy;
    let metadata_health = GroupHealth {
        state: if aligned == expected && header.is_some() {
            GroupState::Intact
        } else {
            GroupState::Recovered
        },
        expected,
        valid: aligned,
        duplicates: 0,
    };
    Ok(Opened {
        layout: Layout {
            regions,
            location,
            map: metadata.map.into(),
            drifts: distinct,
            geometry: metadata.geometry,
            index: metadata.index,
            bases,
            generation: None,
        },
        manifest: metadata.manifest,
        header_intact: header.is_some_and(|(_, length)| length == end),
        metadata: NamedGroup {
            name: "metadata".into(),
            health: metadata_health,
            error: None,
        },
    })
}

/// Per-reader caches: the source bytes of the last group read ahead, and the last rebuilt group.
#[derive(Default)]
pub(super) struct Reads {
    window: Option<(usize, Vec<u8>)>,
    rebuilt: Option<(usize, Option<Vec<u8>>, GroupHealth)>,
}

impl Layout {
    pub fn groups(&self) -> usize {
        self.regions.groups.len()
    }

    /// Where the stored payload of a chunk starts in the file.
    pub fn chunk_start(&self, id: usize) -> u64 {
        let (group, offset) = self.location[id];
        (self.regions.groups[group].source.start + offset) as u64
    }

    /// Bytes at the start of the file that hold no chunk: the header.
    pub fn header_len() -> u64 {
        HEADER_LEN as u64
    }

    pub fn group_of(&self, chunk: usize) -> usize {
        self.location[chunk].0
    }

    pub fn is_generation(&self) -> bool {
        self.generation.is_some()
    }

    /// The stored payload of a chunk as found at its position, unchecked. With `ahead`, the whole
    /// source of its group is read once and kept for the next chunks.
    pub fn fast(
        &self,
        source: &mut (impl Read + Seek),
        end: u64,
        reads: &mut Reads,
        id: usize,
        stored: usize,
        ahead: bool,
    ) -> io::Result<Vec<u8>> {
        let (group, offset) = self.location[id];
        let span = &self.regions.groups[group].source;
        if !ahead {
            return read_at(source, end as usize, (span.start + offset) as i64, stored);
        }
        if reads
            .window
            .as_ref()
            .is_none_or(|(cached, _)| *cached != group)
        {
            let bytes = read_at(source, end as usize, span.start as i64, span.len())?;
            reads.window = Some((group, bytes));
        }
        let (_, bytes) = reads.window.as_ref().unwrap();
        Ok(bytes[offset..offset + stored].to_vec())
    }

    /// Every symbol of a group that matches the map at one of the candidate shifts.
    fn symbols(
        &self,
        source: &mut (impl Read + Seek),
        end: usize,
        group: usize,
        map: &[u8],
    ) -> io::Result<Vec<Option<Vec<u8>>>> {
        let span = &self.regions.groups[group];
        let mut symbols = vec![None; span.k + span.r];
        let drifts = if self
            .generation
            .as_ref()
            .is_some_and(|generation| generation.groups[group].is_added())
        {
            &[0][..]
        } else {
            &self.drifts
        };
        for &drift in drifts {
            if symbols.iter().all(Option::is_some) {
                break;
            }
            let data = read_at(
                source,
                end,
                span.source.start as i64 + drift,
                span.source.len(),
            )?;
            let parity = read_at(
                source,
                end,
                span.parity.start as i64 + drift,
                span.parity.len(),
            )?;
            for (esi, symbol) in data.chunks(SYMBOL).chain(parity.chunks(SYMBOL)).enumerate() {
                if symbols[esi].is_none()
                    && symbol_digest(symbol) == map[esi * MAP..(esi + 1) * MAP]
                {
                    let mut symbol = symbol.to_vec();
                    symbol.resize(SYMBOL, 0);
                    symbols[esi] = Some(symbol);
                }
            }
        }
        Ok(symbols)
    }

    /// The group's source bytes from the symbols that survive, with its health.
    pub fn group(
        &self,
        source: &mut (impl Read + Seek),
        end: u64,
        group: usize,
    ) -> io::Result<Outcome> {
        let span = &self.regions.groups[group];
        let owned;
        let recorded = self
            .generation
            .as_ref()
            .map(|generation| generation.groups[group].checked_map(source, end as usize, span))
            .transpose();
        let (map, maps_intact) = match recorded {
            Ok(Some(Some((bytes, intact)))) => {
                owned = bytes;
                (&owned[..], intact)
            }
            Ok(_) => (
                &self.map[span.map * MAP..(span.map + span.k + span.r) * MAP],
                true,
            ),
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                return Ok(Outcome {
                    bytes: None,
                    health: GroupHealth {
                        state: GroupState::Missing,
                        expected: span.k + span.r,
                        valid: 0,
                        duplicates: 0,
                    },
                });
            }
            Err(error) => return Err(error),
        };
        let symbols = self.symbols(source, end as usize, group, map)?;
        let length = span.source.len();
        let valid = symbols.iter().filter(|symbol| symbol.is_some()).count();
        let mut health = GroupHealth {
            state: if maps_intact && valid == symbols.len() {
                GroupState::Intact
            } else {
                GroupState::Recovered
            },
            expected: symbols.len(),
            valid,
            duplicates: 0,
        };
        let payload = if symbols[..span.k].iter().all(Option::is_some) {
            Some(
                symbols[..span.k]
                    .iter()
                    .flatten()
                    .flatten()
                    .copied()
                    .collect::<Vec<u8>>(),
            )
        } else {
            let mut decoder = Decoder::new(transmission(length, SYMBOL));
            symbols
                .into_iter()
                .enumerate()
                .filter_map(|(esi, symbol)| {
                    symbol.map(|symbol| EncodingPacket::new(PayloadId::new(0, esi as u32), symbol))
                })
                .find_map(|packet| decoder.decode(packet))
        };
        let bytes = payload.map(|mut payload| {
            payload.truncate(length);
            payload
        });
        let consistent = bytes.as_ref().is_some_and(|bytes| {
            bytes
                .chunks(SYMBOL)
                .enumerate()
                .all(|(esi, symbol)| symbol_digest(symbol) == map[esi * MAP..(esi + 1) * MAP])
        });
        if !consistent {
            health.state = GroupState::Missing;
        }
        Ok(Outcome {
            bytes: bytes.filter(|_| consistent),
            health,
        })
    }

    /// A chunk's payload, checked symbol by symbol and rebuilt with its group when needed.
    pub fn chunk(
        &self,
        source: &mut (impl Read + Seek),
        end: u64,
        reads: &mut Reads,
        id: usize,
        stored: usize,
    ) -> io::Result<Outcome> {
        let (group, offset) = self.location[id];
        if reads
            .rebuilt
            .as_ref()
            .is_none_or(|(cached, _, _)| *cached != group)
        {
            let outcome = self.group(source, end, group)?;
            reads.rebuilt = Some((group, outcome.bytes, outcome.health));
        }
        let (_, bytes, health) = reads.rebuilt.as_ref().unwrap();
        Ok(Outcome {
            bytes: bytes
                .as_ref()
                .map(|bytes| bytes[offset..offset + stored].to_vec()),
            health: *health,
        })
    }

    /// The semantic index group, when the archive has one.
    pub fn index(&self, source: &mut (impl Read + Seek), end: u64) -> io::Result<Option<Outcome>> {
        if self.index.is_none() {
            return Ok(None);
        }
        let mut outcome = self.group(source, end, self.groups() - 1)?;
        let digest = self.index.as_ref().map(IndexDescriptor::digest);
        if outcome
            .bytes
            .as_ref()
            .is_some_and(|bytes| Some(blake3::hash(bytes).to_hex().to_string()) != digest)
        {
            outcome.bytes = None;
            outcome.health.state = GroupState::Missing;
        }
        Ok(Some(outcome))
    }
}

#[cfg(test)]
mod tests;
