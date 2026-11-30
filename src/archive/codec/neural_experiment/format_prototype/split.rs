//! Bench container with source data, parity and metadata in separate regions.
//!
//! `[header 32 B][source region][metadata copy A][parity region][metadata copy B]`
//!
//! The source region holds the chunk payloads back to back, so a healthy read of a chunk is one
//! contiguous read, checked by the chunk's content digest after decoding. Each RaptorQ group
//! covers up to `group_limit` bytes of that region, and its repair symbols sit in the parity
//! region. An integrity map with a truncated BLAKE3 per source and repair symbol tells which
//! symbols survived. The map and a binary manifest with raw digests form the metadata, which is
//! compressed and RaptorQ-coded into self-identifying capsules. Copy A holds the source symbols
//! and two repair symbols, copy B as many other repair symbols, so either copy decodes alone.
//! The header points at copy A and records the archive length. A reader also scans for capsules,
//! and tries the shifts it observes on the metadata when a data symbol fails at its position.

use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;

use raptorq::{Decoder, Encoder, EncodingPacket, ObjectTransmissionInformation, PayloadId};

use super::plan::{Entry, File, Plan};
use super::restore::{ChunkInfo, Payloads};
use crate::MAX_INPUT;
use crate::archive::invalid;

const MAGIC: &[u8; 6] = b"HOLOx\x01";
pub(super) const HEADER_LEN: usize = 32;
pub(super) const SYMBOL: usize = 1024;
/// Bytes of BLAKE3 kept per symbol in the integrity map.
const MAP: usize = 8;
const META_MAGIC: &[u8; 4] = b"HXMD";
const META_SYMBOL: usize = 1024;
const META_HEAD: usize = 4 + 2 + 2 + 4 + 32;
pub(super) const META_CAPSULE: usize = META_HEAD + META_SYMBOL + 8;
/// Repair symbols beyond K in each copy, so one copy alone decodes reliably.
const META_SPARE: usize = 2;
/// How far around its expected position a reader looks for a metadata capsule.
const DRIFT: usize = 8192;
/// Bytes scanned for metadata capsules before the copy size is known.
const SCAN: usize = 4 << 20;

#[derive(Clone, Copy, Debug)]
pub(super) struct Geometry {
    /// Payload bytes per RaptorQ group.
    pub group_limit: usize,
    /// A group of K source symbols gets ceil(K / divisor) + extra repair symbols.
    pub divisor: usize,
    pub extra: usize,
    /// Whether a last group under half the limit shares the bytes of the one before evenly.
    pub balanced: bool,
}

impl Geometry {
    /// The release protection: groups of up to 256 KiB with ceil(K/3) + 4 repair symbols.
    pub const CURRENT: Self = Self {
        group_limit: MAX_INPUT,
        divisor: 3,
        extra: 4,
        balanced: false,
    };

    pub fn repairs(self, source: usize) -> usize {
        source.div_ceil(self.divisor) + self.extra
    }
}

#[derive(Clone)]
pub(super) struct GroupSpan {
    pub source: Range<usize>,
    pub parity: Range<usize>,
    pub k: usize,
    pub r: usize,
    /// Index of the group's first symbol in the integrity map.
    map: usize,
}

/// Where the regions of an archive are expected, from its metadata.
#[derive(Clone)]
pub(super) struct Regions {
    pub copy_a: Range<usize>,
    pub parity: Range<usize>,
    pub copy_b: Range<usize>,
    pub groups: Vec<GroupSpan>,
    /// Integrity map bytes, inside the metadata.
    pub map: usize,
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
        let parity = copy_a.end..position;
        let copy_b = position..position + capsules * META_CAPSULE;
        Self {
            copy_a,
            parity,
            copy_b,
            groups,
            map: map * MAP,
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
/// group under half the limit is merged with the one before and split again near the middle, at
/// a chunk boundary: a small group gets few repair symbols, so damage that reaches it costs its
/// files at a much lower share of the archive.
fn group_lengths(stored: &[usize], geometry: Geometry) -> Vec<usize> {
    let limit = geometry.group_limit;
    // Bytes and chunks of each group.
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

pub(super) fn write(plan: &Plan, geometry: Geometry) -> io::Result<(Vec<u8>, Regions)> {
    let stored: Vec<_> = plan
        .chunks
        .iter()
        .map(|chunk| chunk.payload.len())
        .collect();
    let lengths = group_lengths(&stored, geometry);
    let mut output = vec![0; HEADER_LEN];
    for chunk in &plan.chunks {
        output.extend_from_slice(&chunk.payload);
    }
    let mut parity = Vec::new();
    let mut map = Vec::new();
    let mut start = HEADER_LEN;
    for &length in &lengths {
        let data = &output[start..start + length];
        let k = length.div_ceil(SYMBOL);
        let encoder = Encoder::new(data, transmission(length, SYMBOL));
        for symbol in data.chunks(SYMBOL) {
            map.extend_from_slice(&symbol_digest(symbol));
        }
        debug_assert_eq!(map.len() % MAP, 0);
        for packet in encoder.get_block_encoders()[0].repair_packets(0, geometry.repairs(k) as u32)
        {
            map.extend_from_slice(&symbol_digest(packet.data()));
            parity.extend_from_slice(packet.data());
        }
        start += length;
    }
    let metadata = encode_metadata(plan, geometry, &lengths, &map)?;
    let (copy_a, copy_b) = capsules(&metadata);
    let copy_a_start = output.len();
    let capsules = copy_a.len() / META_CAPSULE;
    output.extend(copy_a);
    output.extend(parity);
    output.extend(copy_b);
    let length = output.len() as u64;
    output[..6].copy_from_slice(MAGIC);
    output[8..16].copy_from_slice(&(copy_a_start as u64).to_le_bytes());
    output[16..24].copy_from_slice(&length.to_le_bytes());
    let check = blake3::hash(&output[..24]);
    output[24..32].copy_from_slice(&check.as_bytes()[..8]);
    let regions = Regions::new(&lengths, geometry, capsules);
    debug_assert_eq!(regions.copy_b.end, output.len());
    Ok((output, regions))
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

/// Whether a file's digest is implied: an empty file, or one chunk whose digest it shares.
fn implied(file: &File) -> bool {
    file.chunks.len() <= 1
}

/// The binary manifest and the integrity map, compressed. Structure first, then raw digests.
fn encode_metadata(
    plan: &Plan,
    geometry: Geometry,
    lengths: &[usize],
    map: &[u8],
) -> io::Result<Vec<u8>> {
    let mut output = vec![1, u8::from(plan.folder)];
    for value in [geometry.group_limit, geometry.divisor, geometry.extra] {
        put(&mut output, value as u64);
    }
    put(&mut output, u64::from(geometry.balanced));
    put(&mut output, lengths.len() as u64);
    for &length in lengths {
        put(&mut output, length as u64);
    }
    put(&mut output, plan.chunks.len() as u64);
    for (id, chunk) in plan.chunks.iter().enumerate() {
        put(&mut output, chunk.payload.len() as u64);
        put(&mut output, chunk.size as u64);
        put(&mut output, u64::from(chunk.codec));
        put(&mut output, chunk.base.map_or(0, |base| (id - base) as u64));
    }
    put(&mut output, plan.entries.len() as u64);
    let mut previous: &[u8] = &[];
    for entry in &plan.entries {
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
    for chunk in &plan.chunks {
        output.extend_from_slice(chunk.hash.as_bytes());
    }
    for file in plan.entries.iter().filter_map(|entry| entry.file.as_ref()) {
        if !implied(file) {
            output.extend_from_slice(file.hash.as_bytes());
        }
    }
    output.extend_from_slice(map);
    zstd::bulk::compress(&output, 9)
}

struct Metadata {
    geometry: Geometry,
    lengths: Vec<usize>,
    stored: Vec<usize>,
    info: Vec<ChunkInfo>,
    entries: Vec<Entry>,
    map: Vec<u8>,
}

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> io::Result<&'a [u8]> {
        let (head, tail) = self
            .0
            .split_at_checked(count)
            .ok_or_else(|| invalid("truncated bench metadata"))?;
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
        Err(invalid("invalid varint in bench metadata"))
    }

    fn size(&mut self, limit: usize) -> io::Result<usize> {
        usize::try_from(self.get()?)
            .ok()
            .filter(|&value| value <= limit)
            .ok_or_else(|| invalid("bench metadata value out of range"))
    }

    fn digest(&mut self) -> io::Result<blake3::Hash> {
        Ok(blake3::Hash::from_bytes(self.take(32)?.try_into().unwrap()))
    }
}

fn decode_metadata(compressed: &[u8]) -> io::Result<Metadata> {
    let raw = zstd::stream::decode_all(compressed)?;
    let mut bytes = Bytes(&raw);
    if bytes.take(1)? != [1] {
        return Err(invalid("unknown bench metadata version"));
    }
    let folder = bytes.take(1)?[0] == 1;
    let geometry = Geometry {
        group_limit: bytes.size(1 << 30)?,
        divisor: bytes.size(1 << 16)?.max(1),
        extra: bytes.size(1 << 16)?,
        balanced: bytes.size(1)? == 1,
    };
    let lengths = (0..bytes.size(1 << 24)?)
        .map(|_| bytes.size(geometry.group_limit))
        .collect::<io::Result<Vec<_>>>()?;
    let count = bytes.size(1 << 24)?;
    let mut stored = Vec::with_capacity(count);
    let mut info = Vec::with_capacity(count);
    for id in 0..count {
        stored.push(bytes.size(1 << 24)?);
        let size = bytes.size(1 << 24)?;
        let codec = u16::try_from(bytes.get()?).map_err(|_| invalid("invalid codec"))?;
        let back = bytes.size(id)?;
        info.push(ChunkInfo {
            hash: blake3::hash(b""),
            size,
            codec,
            base: (back > 0).then(|| id - back),
        });
    }
    let mut entries = Vec::new();
    let mut previous = Vec::new();
    for _ in 0..bytes.size(1 << 24)? {
        let shared = bytes.size(previous.len())?;
        let suffix = bytes.size(4096)?;
        previous.truncate(shared);
        previous.extend_from_slice(bytes.take(suffix)?);
        let path = String::from_utf8(previous.clone()).map_err(|_| invalid("invalid path"))?;
        let file = match bytes.size(1 << 24)? {
            0 => None,
            refs => {
                let mut chunks = Vec::with_capacity(refs - 1);
                let mut next = 0_i64;
                for _ in 1..refs {
                    let id = next + unzigzag(bytes.get()?);
                    let id = usize::try_from(id)
                        .ok()
                        .filter(|&id| id < count)
                        .ok_or_else(|| invalid("unknown chunk reference"))?;
                    chunks.push(id);
                    next = id as i64 + 1;
                }
                Some(File {
                    size: 0,
                    hash: blake3::hash(b""),
                    chunks,
                })
            }
        };
        entries.push(Entry { path, file });
    }
    for chunk in &mut info {
        chunk.hash = bytes.digest()?;
    }
    for file in entries.iter_mut().filter_map(|entry| entry.file.as_mut()) {
        file.size = file.chunks.iter().map(|&id| info[id].size as u64).sum();
        file.hash = match file.chunks.as_slice() {
            [] => blake3::hash(b""),
            [id] => info[*id].hash,
            _ => bytes.digest()?,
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
    if !bytes.0.is_empty() || !folder && entries.len() != 1 {
        return Err(invalid("unexpected bench metadata layout"));
    }
    if group_lengths(&stored, geometry) != lengths {
        return Err(invalid("groups do not match the chunk table"));
    }
    Ok(Metadata {
        geometry,
        lengths,
        stored,
        info,
        entries,
        map,
    })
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

    /// Capsules per copy, from the identity seen most.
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
                let mut blob: Vec<u8> = (0..identity.k)
                    .flat_map(|esi| symbols[&esi].0.iter().copied())
                    .collect();
                blob.truncate(identity.length);
                Some(blob)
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

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Health {
    pub damaged_symbols: usize,
    pub recovered_groups: usize,
    pub missing_groups: usize,
}

pub(super) struct Reader<R> {
    source: R,
    end: usize,
    pub regions: Regions,
    pub info: Vec<ChunkInfo>,
    pub entries: Vec<Entry>,
    stored: Vec<usize>,
    location: Vec<(usize, usize)>,
    map: Vec<u8>,
    /// Shifts to try for data symbols, no shift first.
    drifts: Vec<i64>,
    window: Option<(usize, Vec<u8>)>,
    recovered: Option<(usize, Option<Vec<u8>>)>,
    pub read_ahead: bool,
    pub health: Health,
}

fn parse_header(bytes: &[u8]) -> Option<(usize, usize)> {
    (bytes.len() == HEADER_LEN
        && bytes.starts_with(MAGIC)
        && blake3::hash(&bytes[..24]).as_bytes()[..8] == bytes[24..32])
        .then(|| {
            (
                u64::from_le_bytes(bytes[8..16].try_into().unwrap()) as usize,
                u64::from_le_bytes(bytes[16..24].try_into().unwrap()) as usize,
            )
        })
}

impl<R: Read + Seek> Reader<R> {
    pub fn open(mut source: R) -> io::Result<Self> {
        let end = source.seek(SeekFrom::End(0))? as usize;
        let header = parse_header(&read_at(&mut source, end, 0, HEADER_LEN)?);
        let mut found = Found::default();
        // Copy A follows the source region, where the header points.
        if let Some((copy_a, _)) = header {
            found.scan_copy(&mut source, end, copy_a as i64)?;
        }
        let mut decoded = found.decode();
        if decoded.is_none() {
            // Copy B ends the archive. One capsule tells how long a copy is.
            let tail = (16 * META_CAPSULE + DRIFT).min(end);
            found.scan(
                &read_at(&mut source, end, (end - tail) as i64, tail)?,
                end - tail,
            );
            if let Some(per_copy) = found.per_copy() {
                let span = (per_copy * META_CAPSULE + DRIFT).min(end);
                found.scan(
                    &read_at(&mut source, end, (end - span) as i64, span)?,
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
            found.scan_copy(&mut source, end, copy_a as i64 + end as i64 - length as i64)?;
            decoded = found.decode();
        }
        if decoded.is_none() {
            // Last resort: every capsule in the archive.
            for start in (0..end).step_by(SCAN) {
                let length = (SCAN + META_CAPSULE).min(end - start);
                found.scan(&read_at(&mut source, end, start as i64, length)?, start);
            }
            decoded = found.decode();
        }
        let (blob, identity) = decoded.ok_or_else(|| invalid("bench metadata is unrecoverable"))?;
        let metadata = decode_metadata(&blob)?;
        let per_copy = identity.k + META_SPARE;
        let regions = Regions::new(&metadata.lengths, metadata.geometry, per_copy);
        let capsules = &found.0[&identity];
        let mut drifts = vec![0, end as i64 - regions.copy_b.end as i64];
        for (&esi, &(_, offset)) in capsules {
            let expected = if esi < per_copy {
                regions.copy_a.start + esi * META_CAPSULE
            } else {
                regions.copy_b.start + (esi - per_copy) * META_CAPSULE
            };
            drifts.push(offset as i64 - expected as i64);
        }
        let mut distinct = Vec::new();
        for drift in drifts {
            if !distinct.contains(&drift) {
                distinct.push(drift);
            }
        }
        let mut location = Vec::with_capacity(metadata.stored.len());
        let (mut group, mut offset) = (0, 0);
        for &stored in &metadata.stored {
            if offset > 0 && offset + stored > metadata.lengths[group] {
                group += 1;
                offset = 0;
            }
            location.push((group, offset));
            offset += stored;
        }
        Ok(Self {
            source,
            end,
            regions,
            info: metadata.info,
            entries: metadata.entries,
            stored: metadata.stored,
            location,
            map: metadata.map,
            drifts: distinct,
            window: None,
            recovered: None,
            read_ahead: true,
            health: Health::default(),
        })
    }

    fn map_entry(&self, group: usize, esi: usize) -> &[u8] {
        let index = self.regions.groups[group].map + esi;
        &self.map[index * MAP..(index + 1) * MAP]
    }

    /// The bytes of a chunk at `drift` when every symbol they touch matches the map.
    fn verified(
        &mut self,
        group: usize,
        offset: usize,
        stored: usize,
        drift: i64,
    ) -> io::Result<Option<Vec<u8>>> {
        let source = self.regions.groups[group].source.clone();
        let first = offset / SYMBOL;
        let last = (offset + stored - 1) / SYMBOL;
        let start = source.start + first * SYMBOL;
        let stop = (source.start + (last + 1) * SYMBOL).min(source.end);
        let bytes = read_at(
            &mut self.source,
            self.end,
            start as i64 + drift,
            stop - start,
        )?;
        for (index, symbol) in bytes.chunks(SYMBOL).enumerate() {
            if symbol_digest(symbol) != self.map_entry(group, first + index) {
                return Ok(None);
            }
        }
        let skip = offset - first * SYMBOL;
        Ok(Some(bytes[skip..skip + stored].to_vec()))
    }

    /// Every symbol of a group that matches the map at one of the candidate shifts.
    fn symbols(&mut self, group: usize) -> io::Result<Vec<Option<Vec<u8>>>> {
        let span = self.regions.groups[group].clone();
        let mut symbols = vec![None; span.k + span.r];
        for drift in self.drifts.clone() {
            if symbols.iter().all(Option::is_some) {
                break;
            }
            let source = read_at(
                &mut self.source,
                self.end,
                span.source.start as i64 + drift,
                span.source.len(),
            )?;
            let parity = read_at(
                &mut self.source,
                self.end,
                span.parity.start as i64 + drift,
                span.parity.len(),
            )?;
            let all = source.chunks(SYMBOL).chain(parity.chunks(SYMBOL));
            for (esi, symbol) in all.enumerate() {
                if symbols[esi].is_none() && symbol_digest(symbol) == self.map_entry(group, esi) {
                    let mut symbol = symbol.to_vec();
                    symbol.resize(SYMBOL, 0);
                    symbols[esi] = Some(symbol);
                }
            }
        }
        Ok(symbols)
    }

    /// The group payload rebuilt from the symbols that survived, if enough did.
    fn rebuild(&mut self, group: usize) -> io::Result<Option<Vec<u8>>> {
        let symbols = self.symbols(group)?;
        let span = self.regions.groups[group].clone();
        let length = span.source.len();
        self.health.damaged_symbols += symbols.iter().filter(|symbol| symbol.is_none()).count();
        let mut payload = if symbols[..span.k].iter().all(Option::is_some) {
            symbols[..span.k]
                .iter()
                .flatten()
                .flatten()
                .copied()
                .collect()
        } else {
            let mut decoder = Decoder::new(transmission(length, SYMBOL));
            let packets = symbols.into_iter().enumerate().filter_map(|(esi, symbol)| {
                symbol.map(|symbol| EncodingPacket::new(PayloadId::new(0, esi as u32), symbol))
            });
            match packets
                .into_iter()
                .find_map(|packet| decoder.decode(packet))
            {
                Some(payload) => payload,
                None => {
                    self.health.missing_groups += 1;
                    return Ok(None);
                }
            }
        };
        payload.truncate(length);
        let consistent = payload
            .chunks(SYMBOL)
            .enumerate()
            .all(|(esi, symbol)| symbol_digest(symbol) == self.map_entry(group, esi));
        if consistent {
            self.health.recovered_groups += 1;
            Ok(Some(payload))
        } else {
            self.health.missing_groups += 1;
            Ok(None)
        }
    }

    /// Check every source and repair symbol, as `verify` does, and rebuild damaged groups.
    pub fn verify(&mut self) -> io::Result<Health> {
        for group in 0..self.regions.groups.len() {
            let symbols = self.symbols(group)?;
            if symbols.iter().any(Option::is_none) {
                self.rebuild(group)?;
            }
        }
        Ok(self.health)
    }
}

impl<R: Read + Seek> Payloads for Reader<R> {
    fn payload(&mut self, id: usize, recover: bool) -> io::Result<Option<Vec<u8>>> {
        let (group, offset) = self.location[id];
        let stored = self.stored[id];
        if !recover {
            if !self.read_ahead {
                let start = self.regions.groups[group].source.start + offset;
                return read_at(&mut self.source, self.end, start as i64, stored).map(Some);
            }
            if self
                .window
                .as_ref()
                .is_none_or(|(cached, _)| *cached != group)
            {
                let source = self.regions.groups[group].source.clone();
                let bytes = read_at(
                    &mut self.source,
                    self.end,
                    source.start as i64,
                    source.len(),
                )?;
                self.window = Some((group, bytes));
            }
            let (_, bytes) = self.window.as_ref().unwrap();
            return Ok(Some(bytes[offset..offset + stored].to_vec()));
        }
        for index in 1..self.drifts.len() {
            if let Some(bytes) = self.verified(group, offset, stored, self.drifts[index])? {
                return Ok(Some(bytes));
            }
        }
        if self
            .recovered
            .as_ref()
            .is_none_or(|(cached, _)| *cached != group)
        {
            let payload = self.rebuild(group)?;
            self.recovered = Some((group, payload));
        }
        let (_, payload) = self.recovered.as_ref().unwrap();
        Ok(payload
            .as_ref()
            .map(|payload| payload[offset..offset + stored].to_vec()))
    }
}
