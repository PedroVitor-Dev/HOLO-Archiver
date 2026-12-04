//! Append-only writable generations over an immutable format 0.7 base.

use std::io::{Read, Seek, SeekFrom, Write};

use serde::{Deserialize, Serialize};

use super::*;
use crate::archive::codec::{BlockEncoder, Coding, packed_signature};
use crate::archive::snapshots::Snapshot;

mod chameleon;
mod delta;

use chameleon::Layer;

const SPOOLED: usize = usize::MAX;

pub(in crate::archive) const MAGIC: &[u8; 6] = b"HOLO\x00\x08";
const MARKER: &[u8; 8] = b"HOLO8END";
const BEGIN: &[u8; 8] = b"HOLO8BEG";
const FOOTER: usize = 96;
const MAX_METADATA: usize = 256 << 20;
const MAX_DEPTH: usize = 16;
const DELTA: &[u8; 4] = b"HODL";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) enum Group {
    Base(usize),
    Added {
        start: usize,
        length: usize,
        hash: [u8; 32],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<Layer>,
    },
}

impl Group {
    fn layer(self) -> Option<Layer> {
        match self {
            Self::Added { layer, .. } => layer,
            Self::Base(_) => None,
        }
    }

    pub(super) fn is_added(self) -> bool {
        matches!(self, Self::Added { .. })
    }

    pub(super) fn checked_map(
        self,
        source: &mut (impl Read + Seek),
        end: usize,
        span: &GroupSpan,
    ) -> io::Result<Option<(Vec<u8>, bool)>> {
        let Self::Added { hash, .. } = self else {
            return Ok(None);
        };
        let length = (span.k + span.r) * MAP;
        let mut map = None;
        let mut valid = 0;
        for start in [span.parity.end, span.parity.end + length] {
            let bytes = read_at(source, end, start as i64, length)?;
            if blake3::hash(&bytes).as_bytes() == &hash {
                map = Some(bytes);
                valid += 1;
            }
        }
        map.map(|bytes| Some((bytes, valid == 2)))
            .ok_or_else(|| invalid("both copies of a generation group's integrity map are damaged"))
    }
}

#[derive(Clone)]
struct Base {
    end: usize,
    spans: Vec<GroupSpan>,
    map: Arc<[u8]>,
    drifts: Vec<i64>,
    geometry: Geometry,
}

#[derive(Clone)]
pub(in crate::archive) struct Layout {
    base: Arc<Base>,
    pub(super) groups: Vec<Group>,
    depth: usize,
    pub(in crate::archive) snapshots: Arc<[Snapshot]>,
}

impl Layout {
    pub(in crate::archive) fn base_end(&self) -> usize {
        self.base.end
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    manifest: Manifest,
    groups: Vec<Group>,
    locations: Vec<(usize, usize)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    snapshots: Vec<Snapshot>,
}

#[derive(Clone, Copy)]
struct Footer {
    base_end: usize,
    start: usize,
    meta: usize,
    length: usize,
    hash: [u8; 32],
    protection: Protection,
}

impl Footer {
    fn encode(self) -> [u8; FOOTER] {
        let mut bytes = [0; FOOTER];
        bytes[..8].copy_from_slice(MARKER);
        for (index, value) in [self.base_end, self.start, self.meta, self.length]
            .into_iter()
            .enumerate()
        {
            let offset = 8 + index * 8;
            bytes[offset..offset + 8].copy_from_slice(&(value as u64).to_le_bytes());
        }
        bytes[40..72].copy_from_slice(&self.hash);
        bytes[72] = match self.protection {
            Protection::None => 0,
            Protection::Normal => 1,
            Protection::High => 2,
            Protection::Chameleon => 3,
        };
        let hash = blake3::hash(&bytes[..80]);
        bytes[80..].copy_from_slice(&hash.as_bytes()[..16]);
        bytes
    }

    fn parse(bytes: &[u8], position: usize) -> Option<Self> {
        if bytes.len() != FOOTER
            || !bytes.starts_with(MARKER)
            || bytes[73..80] != [0; 7]
            || blake3::hash(&bytes[..80]).as_bytes()[..16] != bytes[80..]
        {
            return None;
        }
        let number = |offset| {
            usize::try_from(u64::from_le_bytes(
                bytes[offset..offset + 8].try_into().unwrap(),
            ))
            .ok()
        };
        let footer = Self {
            base_end: number(8)?,
            start: number(16)?,
            meta: number(24)?,
            length: number(32)?,
            hash: bytes[40..72].try_into().ok()?,
            protection: match bytes[72] {
                0 => Protection::None,
                1 => Protection::Normal,
                2 => Protection::High,
                3 => Protection::Chameleon,
                _ => return None,
            },
        };
        if footer.base_end < HEADER_LEN
            || footer.base_end > footer.meta
            || !(1..=MAX_METADATA).contains(&footer.length)
            || footer.meta.checked_add(2 * footer.length)? != footer.start
            || (position != footer.start && position != footer.start.checked_add(FOOTER)?)
        {
            return None;
        }
        Some(footer)
    }
}

/// The front only identifies the version. A complete, checksummed footer publishes a generation.
/// A torn append is skipped in reverse from the physical end back to the immutable base.
pub(in crate::archive) fn open(
    source: &mut (impl Read + Seek),
    end: u64,
) -> io::Result<Option<(Opened, u64)>> {
    let end = usize::try_from(end).map_err(|_| invalid("archive too large"))?;
    let header = read_at(source, end, 0, HEADER_LEN)?;
    let legacy = parse_header(&header)
        .map(|(_, length)| length)
        .filter(|&length| length >= HEADER_LEN);
    let upgraded = header.starts_with(MAGIC);
    let floor = legacy.unwrap_or(0);
    if end < FOOTER || (!upgraded && legacy == Some(end)) {
        return Ok(None);
    }
    let last = read_at(source, end, (end - FOOTER) as i64, FOOTER)?;
    let mut found = Footer::parse(&last, end - FOOTER).map(|footer| (footer, end));
    let pending_first = if let Some(base) = legacy.filter(|&base| end > base) {
        let length = BEGIN.len().min(end - base);
        read_at(source, end, base as i64, length)? == BEGIN[..length]
    } else {
        false
    };
    if found.is_none() && (upgraded || pending_first) {
        let mut stop = end;
        while stop.saturating_sub(floor) >= FOOTER {
            let start = floor.max(stop.saturating_sub(SCAN));
            let tail = read_at(source, end, start as i64, stop - start)?;
            found = tail
                .windows(FOOTER)
                .enumerate()
                .rev()
                .find_map(|(i, bytes)| {
                    Footer::parse(bytes, start + i).map(|footer| (footer, start + i + FOOTER))
                });
            if found.is_some() || start == floor {
                break;
            }
            stop = start + FOOTER - 1;
        }
    }
    let Some((footer, committed_end)) = found else {
        if upgraded {
            return Err(invalid("no committed generation footer was found"));
        }
        if let Some(base_end) = legacy.filter(|_| pending_first) {
            // Format 0.7 remains the last generation during an interrupted first append.
            let mut opened = super::open(source, base_end as u64)?;
            opened.metadata.health.state = GroupState::Recovered;
            return Ok(Some((opened, base_end as u64)));
        }
        return Ok(None);
    };
    open_footer(source, end, upgraded, footer, committed_end).map(Some)
}

pub(in crate::archive) fn open_snapshot(
    source: &mut (impl Read + Seek),
    physical_end: u64,
    requested_end: u64,
    base_end: usize,
) -> io::Result<(Opened, u64)> {
    let end =
        usize::try_from(requested_end).map_err(|_| invalid("snapshot exceeds the format limit"))?;
    if requested_end > physical_end {
        return Err(invalid("snapshot is outside the archive"));
    }
    if end == base_end && base_end > HEADER_LEN {
        return super::open(source, requested_end).map(|opened| (opened, requested_end));
    }
    for distance in [FOOTER, 2 * FOOTER] {
        if let Some(position) = end.checked_sub(distance) {
            let bytes = read_at(source, end, position as i64, FOOTER)?;
            if let Some(footer) = Footer::parse(&bytes, position)
                && footer.base_end == base_end
            {
                return open_footer(source, end, true, footer, position + FOOTER);
            }
        }
    }
    Err(invalid(
        "both publication records for this snapshot are damaged",
    ))
}

fn open_footer(
    source: &mut (impl Read + Seek),
    end: usize,
    upgraded: bool,
    footer: Footer,
    committed_end: usize,
) -> io::Result<(Opened, u64)> {
    let (metadata, depth, intact_copies) = read_manifest(source, end, footer)?;
    let (base, base_intact) = if footer.base_end == HEADER_LEN {
        (standalone_base(footer.protection), upgraded)
    } else {
        let legacy = super::open(source, footer.base_end as u64)?;
        if legacy.layout.geometry != footer.protection.geometry() {
            return Err(invalid("generation protection does not match its base"));
        }
        (
            base(&legacy.layout, footer.base_end),
            legacy.header_intact && legacy.metadata.health.state == GroupState::Intact,
        )
    };
    let mut opened = validate(
        metadata,
        base,
        footer.meta,
        intact_copies,
        committed_end == end,
    )?;
    opened.layout.generation.as_mut().unwrap().depth = depth;
    if !base_intact {
        opened.metadata.health.state = GroupState::Recovered;
    }
    if committed_end != footer.start + 2 * FOOTER
        || read_at(source, end, footer.start as i64, FOOTER)? != footer.encode()
    {
        opened.metadata.health.state = GroupState::Recovered;
        opened.metadata.error =
            Some("a generation publication record is missing or damaged".into());
    }
    Ok((opened, committed_end as u64))
}

fn read_manifest(
    source: &mut (impl Read + Seek),
    end: usize,
    mut footer: Footer,
) -> io::Result<(Metadata, usize, usize)> {
    let mut deltas = Vec::new();
    let mut copies = 2;
    let mut metadata = loop {
        let mut blob = None;
        let mut intact = 0;
        for position in [footer.meta, footer.meta + footer.length] {
            let bytes = read_at(source, end, position as i64, footer.length)?;
            if blake3::hash(&bytes).as_bytes() == &footer.hash {
                blob = Some(bytes);
                intact += 1;
            }
        }
        copies = copies.min(intact);
        let blob = blob
            .ok_or_else(|| invalid("both copies of a required generation manifest are damaged"))?;
        let decoder = zstd::stream::Decoder::new(&blob[..])?;
        let mut raw = Vec::new();
        decoder
            .take(MAX_METADATA as u64 + 1)
            .read_to_end(&mut raw)?;
        if raw.len() > MAX_METADATA {
            return Err(invalid("generation manifest exceeds the format limit"));
        }
        let Some(patch) = raw.strip_prefix(DELTA) else {
            break serde_json::from_slice(&raw).map_err(|error| invalid(error.to_string()))?;
        };
        if patch.len() > 1 << 20 {
            return Err(invalid("generation patch exceeds the metadata limit"));
        }
        let patch: delta::Delta =
            serde_json::from_slice(patch).map_err(|error| invalid(error.to_string()))?;
        if deltas.len() == MAX_DEPTH || patch.previous_end > footer.meta {
            return Err(invalid("invalid generation manifest ancestry"));
        }
        let mut predecessor = None;
        for distance in [FOOTER, 2 * FOOTER] {
            let Some(position) = patch.previous_end.checked_sub(distance) else {
                break;
            };
            let bytes = read_at(source, end, position as i64, FOOTER)?;
            if let Some(previous) = Footer::parse(&bytes, position)
                && previous.base_end == footer.base_end
                && previous.protection == footer.protection
            {
                predecessor = Some(previous);
                break;
            }
        }
        footer =
            predecessor.ok_or_else(|| invalid("generation manifest has no intact predecessor"))?;
        deltas.push(patch);
    };
    let depth = deltas.len();
    for delta in deltas.into_iter().rev() {
        delta.apply(&mut metadata)?;
    }
    Ok((metadata, depth, copies))
}

fn standalone_base(protection: Protection) -> Arc<Base> {
    Arc::new(Base {
        end: HEADER_LEN,
        spans: Vec::new(),
        map: Arc::from([]),
        drifts: vec![0],
        geometry: protection.geometry(),
    })
}

fn base(layout: &super::Layout, end: usize) -> Arc<Base> {
    if let Some(generation) = &layout.generation {
        return generation.base.clone();
    }
    Arc::new(Base {
        end,
        spans: layout.regions.groups.clone(),
        map: layout.map.clone(),
        drifts: layout.drifts.clone(),
        geometry: layout.geometry,
    })
}

fn validate(
    metadata: Metadata,
    base: Arc<Base>,
    meta_start: usize,
    copies: usize,
    at_end: bool,
) -> io::Result<Opened> {
    let Metadata {
        manifest,
        groups,
        locations,
        snapshots,
    } = metadata;
    super::super::snapshots::validate_catalog(&snapshots, base.end, meta_start)?;
    if manifest.chunks.len() != locations.len()
        || manifest.chunks.len() > MAX_CHUNKS
        || manifest.entries.len() > MAX_ENTRIES
        || groups.len() > MAX_CHUNKS
        || manifest.index.is_some()
        || manifest.protection_groups.is_some()
        || manifest
            .dictionary
            .as_ref()
            .is_some_and(|value| !super::super::codec::check_digest(value))
        || (!manifest.folder
            && !matches!(manifest.entries.as_slice(), [entry] if entry.file.is_some()))
    {
        return Err(invalid("invalid generation manifest tables"));
    }
    let mut spans = Vec::with_capacity(groups.len());
    for &group in &groups {
        spans.push(match group {
            Group::Base(id) => base
                .spans
                .get(id)
                .ok_or_else(|| invalid("unknown base group"))?
                .clone(),
            Group::Added {
                start,
                length,
                layer,
                ..
            } => {
                if base.geometry.adaptive != layer.is_some() {
                    return Err(invalid("invalid adaptive group layer"));
                }
                if !(1..=base.geometry.group_limit).contains(&length) || start < base.end {
                    return Err(invalid("invalid appended group length or offset"));
                }
                let k = length.div_ceil(SYMBOL);
                let r = layer.map_or_else(|| base.geometry.repairs(k), |layer| layer.repairs(k));
                let source_end = start
                    .checked_add(length)
                    .ok_or_else(|| invalid("invalid group end"))?;
                let parity_end = source_end
                    .checked_add(r * SYMBOL)
                    .ok_or_else(|| invalid("invalid parity end"))?;
                if parity_end
                    .checked_add(2 * (k + r) * MAP)
                    .is_none_or(|end| end > meta_start)
                {
                    return Err(invalid("appended group exceeds its generation"));
                }
                GroupSpan {
                    source: start..source_end,
                    parity: source_end..parity_end,
                    k,
                    r,
                    map: 0,
                }
            }
        });
    }
    let mut bases = vec![false; manifest.chunks.len()];
    let mut depths = vec![0_u8; manifest.chunks.len()];
    for (id, (chunk, &(group, offset))) in manifest.chunks.iter().zip(&locations).enumerate() {
        let span = spans
            .get(group)
            .ok_or_else(|| invalid("unknown generation chunk group"))?;
        if !(1..=CHUNK_MAX).contains(&chunk.size)
            || chunk.stored == 0
            || offset
                .checked_add(chunk.stored)
                .is_none_or(|end| end > span.source.len())
            || !super::super::codec::check_digest(&chunk.hash)
        {
            return Err(invalid("invalid generation chunk bounds"));
        }
        let delta = matches!(chunk.codec, Codec::Id(super::super::delta::DELTA));
        match chunk.base {
            Some(parent)
                if delta && parent < id && depths[parent] < super::super::delta::MAX_DEPTH =>
            {
                bases[parent] = true;
                depths[id] = depths[parent] + 1;
            }
            None if !delta => {
                chunk.codec.coding()?;
            }
            _ => return Err(invalid("invalid generation delta chain")),
        }
    }
    let mut paths = HashMap::new();
    let mut refs = 0;
    let mut previous: Option<&str> = None;
    for entry in &manifest.entries {
        check_path(&entry.path)?;
        if previous.is_some_and(|path| !path.split('/').cmp(entry.path.split('/')).is_lt())
            || entry
                .path
                .rsplit_once('/')
                .is_some_and(|(parent, _)| paths.get(parent) != Some(&true))
        {
            return Err(invalid("invalid generation path order"));
        }
        previous = Some(&entry.path);
        paths.insert(entry.path.as_str(), entry.file.is_none());
        if let Some(file) = &entry.file {
            refs += file.chunks.len();
            let mut size = 0_u64;
            for &id in &file.chunks {
                size += manifest
                    .chunks
                    .get(id)
                    .ok_or_else(|| invalid("unknown generation chunk"))?
                    .size as u64;
            }
            if refs > MAX_REFS
                || size != file.size
                || (!file.hash.is_empty() && !super::super::codec::check_digest(&file.hash))
            {
                return Err(invalid("invalid generation file"));
            }
        }
    }
    if base.geometry.adaptive {
        for (&(group, _), needed) in locations.iter().zip(chameleon::requirements(&manifest)?) {
            if groups[group].layer().is_none_or(|layer| layer < needed) {
                return Err(invalid("adaptive chunk has insufficient protection"));
            }
        }
    }
    let metadata_health = GroupHealth {
        state: if copies == 2 && at_end {
            GroupState::Intact
        } else {
            GroupState::Recovered
        },
        expected: 2,
        valid: copies,
        duplicates: 0,
    };
    Ok(Opened {
        layout: super::Layout {
            regions: Regions {
                copy_a: 0..0,
                copy_b: 0..0,
                groups: spans,
            },
            location: locations,
            map: base.map.clone(),
            drifts: base.drifts.clone(),
            geometry: base.geometry,
            index: None,
            bases,
            generation: Some(Layout {
                base,
                groups,
                depth: 0,
                snapshots: snapshots.into(),
            }),
        },
        manifest,
        header_intact: at_end,
        metadata: NamedGroup {
            name: "generation-manifest".into(),
            health: metadata_health,
            error: None,
        },
    })
}

pub(crate) trait Content {
    fn read_at(&mut self, offset: u64, output: &mut [u8]) -> io::Result<usize>;
    fn unchanged(&self, offset: u64, length: usize) -> bool;
}

#[derive(Default)]
struct Pending {
    bytes: Vec<u8>,
    group: Option<usize>,
}

pub(in crate::archive) struct Writer<'a> {
    file: &'a mut File,
    old: Option<(&'a Manifest, &'a super::Layout)>,
    base: Arc<Base>,
    manifest: Manifest,
    imported: HashMap<usize, usize>,
    imported_groups: HashMap<usize, usize>,
    hashes: HashMap<blake3::Hash, usize>,
    groups: Vec<Group>,
    locations: Vec<(usize, usize)>,
    encoder: BlockEncoder<'static>,
    pending: [Pending; 3],
    spool: Option<File>,
    refs: usize,
    append_start: Option<u64>,
    snapshots: Vec<Snapshot>,
}

impl<'a> Writer<'a> {
    pub(in crate::archive) fn new(
        file: &'a mut File,
        old: &'a Manifest,
        layout: &'a super::Layout,
        end: u64,
        folder: bool,
    ) -> io::Result<Self> {
        file.seek(SeekFrom::Start(end))?;
        if layout.generation.is_none() {
            file.write_all(BEGIN)?;
        }
        Self::start(
            file,
            base(layout, end as usize),
            Some((old, layout)),
            Some(end),
            folder,
        )
    }

    pub(in crate::archive) fn standalone(
        file: &'a mut File,
        protection: Protection,
    ) -> io::Result<Self> {
        let mut header = [0; HEADER_LEN];
        header[..MAGIC.len()].copy_from_slice(MAGIC);
        file.write_all(&header)?;
        Self::start(file, standalone_base(protection), None, None, false)
    }

    fn start(
        file: &'a mut File,
        base: Arc<Base>,
        old: Option<(&'a Manifest, &'a super::Layout)>,
        append_start: Option<u64>,
        folder: bool,
    ) -> io::Result<Self> {
        let mut encoder = BlockEncoder::new(None, 3)?;
        encoder.structured = true;
        let groups = old
            .and_then(|(_, layout)| layout.generation.as_ref())
            .map_or_else(Vec::new, |generation| generation.groups.clone());
        let imported_groups = (0..groups.len()).map(|id| (id, id)).collect();
        let mut snapshots = old
            .and_then(|(_, layout)| layout.generation.as_ref())
            .map_or_else(Vec::new, |layout| layout.snapshots.to_vec());
        if let Some(last) = snapshots.last_mut().filter(|last| last.end == 0) {
            last.end = append_start.expect("snapshot publication endpoint");
        }
        let spool = base
            .geometry
            .adaptive
            .then(tempfile::tempfile)
            .transpose()?;
        Ok(Self {
            file,
            old,
            base,
            manifest: Manifest {
                folder,
                entries: Vec::new(),
                chunks: Vec::new(),
                dictionary: old.and_then(|(manifest, _)| manifest.dictionary.clone()),
                protection_groups: None,
                index: None,
            },
            imported: HashMap::new(),
            imported_groups,
            hashes: HashMap::new(),
            groups,
            locations: Vec::new(),
            encoder,
            pending: Default::default(),
            spool,
            refs: 0,
            append_start,
            snapshots,
        })
    }

    fn add_chunk(&mut self, chunk: Chunk, location: (usize, usize)) -> io::Result<usize> {
        let id = self.manifest.chunks.len();
        if id >= MAX_CHUNKS {
            return Err(invalid("too many chunks in the new generation"));
        }
        self.manifest.chunks.push(chunk);
        self.locations.push(location);
        Ok(id)
    }

    fn reference(&mut self, id: usize, chunks: &mut Vec<usize>) -> io::Result<()> {
        self.refs += 1;
        if self.refs > MAX_REFS {
            return Err(invalid("too many chunk references in the new generation"));
        }
        chunks.push(id);
        Ok(())
    }

    fn import(&mut self, id: usize) -> io::Result<usize> {
        if let Some(&mapped) = self.imported.get(&id) {
            return Ok(mapped);
        }
        let (old, layout) = self.old.expect("snapshot writer");
        let mut chunk = old.chunks[id].clone();
        chunk.base = chunk.base.map(|base| self.import(base)).transpose()?;
        let (group, offset) = layout.location[id];
        let new_group = *self.imported_groups.entry(group).or_insert_with(|| {
            let new_group = self.groups.len();
            let reference = layout
                .generation
                .as_ref()
                .map_or(Group::Base(group), |layout| layout.groups[group]);
            self.groups.push(reference);
            new_group
        });
        let hash = blake3::Hash::from_hex(&chunk.hash).map_err(io::Error::other)?;
        let mapped = self.add_chunk(chunk, (new_group, offset))?;
        self.hashes.entry(hash).or_insert(mapped);
        self.imported.insert(id, mapped);
        Ok(mapped)
    }

    fn encode(&mut self, name: &str, bytes: &[u8]) -> io::Result<usize> {
        let hash = blake3::hash(bytes);
        if let Some(&id) = self.hashes.get(&hash) {
            return Ok(id);
        }
        let (codec, payload) = self.encoder.encode(name, bytes, packed_signature(bytes))?;
        let payload = payload.into_owned();
        let chunk = Chunk {
            offset: 0,
            stored: payload.len(),
            size: bytes.len(),
            codec: codec.tag(),
            hash: hash.to_hex().to_string(),
            base: None,
            payload_hash: None,
        };
        let location = self.place(&payload)?;
        let id = self.add_chunk(chunk, location)?;
        self.hashes.insert(hash, id);
        Ok(id)
    }

    fn place(&mut self, payload: &[u8]) -> io::Result<(usize, usize)> {
        if let Some(spool) = &mut self.spool {
            let offset = usize::try_from(spool.stream_position()?)
                .map_err(|_| invalid("adaptive spool exceeds platform limits"))?;
            spool.write_all(payload)?;
            return Ok((SPOOLED, offset));
        }
        self.place_in(payload, Layer::Standard)
    }

    fn place_in(&mut self, payload: &[u8], layer: Layer) -> io::Result<(usize, usize)> {
        let index = layer as usize;
        if self.pending[index].bytes.len() + payload.len() > self.base.geometry.group_limit {
            self.seal(layer)?;
        }
        let pending = &mut self.pending[index];
        let group = *pending.group.get_or_insert_with(|| {
            let id = self.groups.len();
            self.groups.push(Group::Base(usize::MAX));
            id
        });
        let location = (group, pending.bytes.len());
        pending.bytes.extend_from_slice(payload);
        Ok(location)
    }

    pub(in crate::archive) fn add_payload(&mut self, payload: &[u8]) -> io::Result<()> {
        let location = self.place(payload)?;
        self.locations.push(location);
        Ok(())
    }

    pub(in crate::archive) fn finish_pack(mut self, manifest: Manifest) -> io::Result<u64> {
        self.manifest = manifest;
        let (prepared, file) = self.prepare()?;
        prepared.publish(file)
    }

    fn seal(&mut self, layer: Layer) -> io::Result<()> {
        let pending = &mut self.pending[layer as usize];
        let Some(id) = pending.group.take() else {
            return Ok(());
        };
        let length = pending.bytes.len();
        let start = self.file.stream_position()? as usize;
        self.file.write_all(&pending.bytes)?;
        let k = length.div_ceil(SYMBOL);
        let r = if self.base.geometry.adaptive {
            layer.repairs(k)
        } else {
            self.base.geometry.repairs(k)
        };
        let mut map = Vec::with_capacity((k + r) * MAP);
        for symbol in pending.bytes.chunks(SYMBOL) {
            map.extend_from_slice(&symbol_digest(symbol));
        }
        if r != 0 {
            let encoder = Encoder::new(&pending.bytes, transmission(length, SYMBOL));
            for packet in encoder.get_block_encoders()[0].repair_packets(0, r as u32) {
                map.extend_from_slice(&symbol_digest(packet.data()));
                self.file.write_all(packet.data())?;
            }
        }
        self.file.write_all(&map)?;
        self.file.write_all(&map)?;
        self.groups[id] = Group::Added {
            start,
            length,
            hash: *blake3::hash(&map).as_bytes(),
            layer: self.base.geometry.adaptive.then_some(layer),
        };
        pending.bytes.clear();
        Ok(())
    }

    fn place_adaptive(&mut self) -> io::Result<()> {
        let Some(mut spool) = self.spool.take() else {
            return Ok(());
        };
        let requirements = chameleon::requirements(&self.manifest)?;
        let origins: HashMap<_, _> = self
            .imported_groups
            .iter()
            .map(|(&old, &new)| (new, old))
            .collect();
        let mut scratch = Vec::new();
        let mut cache = None;
        for (id, needed) in requirements.into_iter().enumerate() {
            let (group, offset) = self.locations[id];
            let size = self.manifest.chunks[id].stored;
            let payload = if group == SPOOLED {
                scratch.resize(size, 0);
                spool.seek(SeekFrom::Start(offset as u64))?;
                spool.read_exact(&mut scratch)?;
                &scratch
            } else {
                if self.groups[group]
                    .layer()
                    .is_some_and(|layer| layer >= needed)
                {
                    continue;
                }
                if !cache.as_ref().is_some_and(|(cached, _)| *cached == group) {
                    let (_, layout) = self.old.expect("imported group has a prior layout");
                    let position = self.file.stream_position()?;
                    let (source, _) = layout
                        .group(self.file, self.append_start.unwrap(), origins[&group])?
                        .required("group to promote")?;
                    self.file.seek(SeekFrom::Start(position))?;
                    cache = Some((group, source));
                }
                &cache.as_ref().unwrap().1[offset..offset + size]
            };
            self.locations[id] = self.place_in(payload, needed)?;
        }
        Ok(())
    }

    pub(in crate::archive) fn preserve(&mut self, index: usize) -> io::Result<ArchivedFile> {
        let (manifest, _) = self.old.expect("snapshot writer");
        let old = manifest.entries[index].file.as_ref().expect("mounted file");
        let mut file = ArchivedFile {
            size: old.size,
            hash: old.hash.clone(),
            chunks: Vec::with_capacity(old.chunks.len()),
        };
        for &id in &old.chunks {
            let mapped = self.import(id)?;
            self.reference(mapped, &mut file.chunks)?;
        }
        Ok(file)
    }

    pub(in crate::archive) fn change(
        &mut self,
        path: &str,
        original: Option<usize>,
        size: u64,
        data: &mut dyn Content,
    ) -> io::Result<ArchivedFile> {
        let mut offset = 0;
        let mut buffer = vec![0; CHUNK_MAX];
        let mut file = ArchivedFile {
            size,
            hash: String::new(),
            chunks: Vec::new(),
        };
        if let Some(index) = original {
            let (manifest, _) = self.old.expect("snapshot writer");
            let old = manifest.entries[index].file.as_ref().expect("mounted file");
            for &id in &old.chunks {
                if offset >= size {
                    break;
                }
                let old_size = manifest.chunks[id].size;
                let len = (size - offset).min(old_size as u64) as usize;
                let mapped = if len == old_size && data.unchanged(offset, len) {
                    self.import(id)?
                } else {
                    let bytes = &mut buffer[..len];
                    Self::read_change(data, offset, bytes)?;
                    if len == old_size
                        && blake3::hash(bytes).to_hex().as_str() == manifest.chunks[id].hash
                    {
                        self.import(id)?
                    } else {
                        self.encode(path, bytes)?
                    }
                };
                self.reference(mapped, &mut file.chunks)?;
                offset += len as u64;
            }
        }
        while offset < size {
            let len = (size - offset).min(CHUNK_MAX as u64) as usize;
            let bytes = &mut buffer[..len];
            Self::read_change(data, offset, bytes)?;
            let id = self.encode(path, bytes)?;
            self.reference(id, &mut file.chunks)?;
            offset += len as u64;
        }
        if file.chunks.len() <= 1 {
            file.hash = file.chunks.first().map_or_else(
                || blake3::hash(b"").to_hex().to_string(),
                |&id| self.manifest.chunks[id].hash.clone(),
            );
        }
        Ok(file)
    }

    fn read_change(data: &mut dyn Content, offset: u64, buffer: &mut [u8]) -> io::Result<()> {
        if data.read_at(offset, buffer)? != buffer.len() {
            return Err(invalid("short read from the mounted edit"));
        }
        Ok(())
    }

    pub(in crate::archive) fn snapshot_block(
        &mut self,
        path: &str,
        bytes: &[u8],
        previous: &HashMap<blake3::Hash, usize>,
        file: &mut ArchivedFile,
    ) -> io::Result<()> {
        let hash = blake3::hash(bytes);
        let id = if let Some(&id) = self.hashes.get(&hash) {
            id
        } else if let Some(&id) = previous.get(&hash) {
            self.import(id)?
        } else {
            self.encode(path, bytes)?
        };
        self.reference(id, &mut file.chunks)
    }

    pub(in crate::archive) fn mark_snapshot(&mut self, timestamp: u64) -> io::Result<usize> {
        let end = self.append_start.expect("append-only snapshot");
        if self.snapshots.is_empty() {
            self.snapshots.push(Snapshot {
                end,
                timestamp: None,
            });
        }
        if self.snapshots.len() >= super::super::snapshots::MAX_SNAPSHOTS {
            return Err(invalid("snapshot catalog exceeds the format limit"));
        }
        self.snapshots.push(Snapshot {
            end: 0,
            timestamp: Some(timestamp),
        });
        Ok(self.snapshots.len())
    }

    pub(in crate::archive) fn entry(
        &mut self,
        path: String,
        file: Option<ArchivedFile>,
    ) -> io::Result<()> {
        if self.manifest.entries.len() >= MAX_ENTRIES {
            return Err(invalid("too many files in the new generation"));
        }
        self.manifest.entries.push(Entry { path, file });
        Ok(())
    }

    pub(in crate::archive) fn prepare(mut self) -> io::Result<(Prepared, &'a mut File)> {
        self.place_adaptive()?;
        for layer in Layer::ALL {
            self.seal(layer)?;
        }
        self.compact_groups();
        if !self
            .manifest
            .chunks
            .iter()
            .any(|chunk| chunk.codec.coding().ok() == Some(Coding::ZstdDictionary))
        {
            self.manifest.dictionary = None;
        }
        let meta = self.file.stream_position()? as usize;
        let metadata = Metadata {
            manifest: self.manifest,
            groups: self.groups,
            locations: self.locations,
            snapshots: self.snapshots,
        };
        let patch = self
            .old
            .zip(self.append_start)
            .and_then(|((old, layout), start)| {
                let depth = layout.generation.as_ref()?.depth;
                if depth == MAX_DEPTH {
                    return None;
                }
                let delta = delta::Delta::between(start as usize, old, layout, &metadata)?;
                let mut raw = DELTA.to_vec();
                serde_json::to_writer(&mut raw, &delta).ok()?;
                (raw.len() <= 1 << 20).then_some((raw, depth + 1))
            });
        let (raw, depth) = match patch {
            Some(patch) => patch,
            None => (serde_json::to_vec(&metadata).map_err(io::Error::other)?, 0),
        };
        if raw.len() > MAX_METADATA {
            return Err(invalid("generation manifest exceeds the format limit"));
        }
        let blob = zstd::bulk::compress(&raw, 3)?;
        let footer = Footer {
            base_end: self.base.end,
            start: meta + 2 * blob.len(),
            meta,
            length: blob.len(),
            hash: *blake3::hash(&blob).as_bytes(),
            protection: self.base.geometry.protection().expect("supported geometry"),
        };
        let mut opened = validate(metadata, self.base, meta, 2, true)?;
        opened.layout.generation.as_mut().unwrap().depth = depth;
        self.file.write_all(&blob)?;
        self.file.write_all(&blob)?;
        if let Some(start) = self.append_start {
            for (id, span) in opened.layout.regions.groups.iter().enumerate() {
                if span.source.start as u64 >= start
                    && opened
                        .layout
                        .group(self.file, footer.start as u64, id)?
                        .health
                        .state
                        != GroupState::Intact
                {
                    return Err(invalid("new generation protection failed readback"));
                }
            }
        }
        // Allocate both publication slots before either one can be mistaken for an
        // acknowledged generation, so ordinary disk exhaustion fails before publication.
        self.file.seek(SeekFrom::Start(footer.start as u64))?;
        self.file.write_all(&[0; FOOTER * 2])?;
        self.file.sync_all()?;
        Ok((Prepared { footer, opened }, self.file))
    }

    fn compact_groups(&mut self) {
        let mut used = vec![false; self.groups.len()];
        for &(group, _) in &self.locations {
            used[group] = true;
        }
        let active = used.iter().filter(|&&used| used).count();
        if self.groups.len() > MAX_CHUNKS || self.groups.len() > active * 2 + 32 {
            let mut next = 0;
            let mut remapped = vec![0; used.len()];
            let mut original = 0;
            self.groups.retain(|_| {
                let keep = used[original];
                if keep {
                    remapped[original] = next;
                    next += 1;
                }
                original += 1;
                keep
            });
            for (group, _) in &mut self.locations {
                *group = remapped[*group];
            }
        }
    }
}

pub(in crate::archive) struct Prepared {
    footer: Footer,
    pub opened: Opened,
}

impl Prepared {
    fn publish_primary(&self, file: &mut (impl Seek + Write)) -> io::Result<u64> {
        file.seek(SeekFrom::Start(self.footer.start as u64))?;
        file.write_all(&self.footer.encode())?;
        Ok((self.footer.start + FOOTER) as u64)
    }

    pub(in crate::archive) fn publish(&self, file: &mut File) -> io::Result<u64> {
        let primary_end = self.publish_primary(file)?;
        if file.write_all(&self.footer.encode()).is_ok() {
            Ok(primary_end + FOOTER as u64)
        } else {
            let _ = file.set_len(primary_end);
            Ok(primary_end)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::archive::{Archive, Container, PackOptions, pack_path_with_options};

    struct Change {
        bytes: Vec<u8>,
        changed_at: u64,
        read: usize,
    }

    impl Content for Change {
        fn read_at(&mut self, offset: u64, output: &mut [u8]) -> io::Result<usize> {
            let offset = offset as usize;
            output.copy_from_slice(&self.bytes[offset..offset + output.len()]);
            self.read += output.len();
            Ok(output.len())
        }

        fn unchanged(&self, offset: u64, length: usize) -> bool {
            !(offset..offset + length as u64).contains(&self.changed_at)
        }
    }

    fn fixture(
        root: &std::path::Path,
        container: Container,
    ) -> io::Result<(Vec<u8>, std::path::PathBuf)> {
        let source = root.join("file.bin");
        let archive = root.join("file.holo");
        let mut state = 0xdeaf_beef_u64;
        let bytes: Vec<_> = (0..CHUNK_MAX * 16)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state as u8
            })
            .collect();
        fs::write(&source, &bytes)?;
        pack_path_with_options(
            &source,
            &archive,
            PackOptions {
                container,
                ..PackOptions::default()
            },
        )?;
        Ok((bytes, archive))
    }

    fn at(cursor: &mut Archive<File>, offset: u64) -> io::Result<u8> {
        let mut byte = [0];
        assert_eq!(cursor.read_range("file.bin", offset, &mut byte)?, 1);
        Ok(byte[0])
    }

    #[test]
    fn chameleon_keeps_deduplication_and_repairs_critical_data() -> io::Result<()> {
        let work = tempfile::tempdir()?;
        let (bytes, _) = fixture(work.path(), Container::V08(Protection::Normal))?;
        let source = work.path().join("mixed");
        fs::create_dir(&source)?;
        // The bulk file is listed first. A later document must raise the shared group's protection.
        fs::write(source.join("A-video.mp4"), &bytes[..128 * 1024])?;
        fs::write(source.join("B-video.mkv"), &bytes[128 * 1024..640 * 1024])?;
        fs::write(source.join("C-default.bin"), &bytes[640 * 1024..768 * 1024])?;
        fs::write(source.join("D-save.sav"), &bytes[..128 * 1024])?;
        let path = work.path().join("mixed.holo");
        let stats = pack_path_with_options(
            &source,
            &path,
            PackOptions {
                container: Container::V08(Protection::Chameleon),
                ..PackOptions::default()
            },
        )?;
        assert_eq!(stats.unique_bytes, 768 * 1024);
        let mut archive = Archive::open(File::open(&path)?)?;
        let layout = archive.split.as_ref().unwrap();
        let group = |name: &str| {
            let file = crate::archive::find_file(&archive.manifest, name).unwrap();
            layout.location[file.chunks[0]].0
        };
        let critical = group("A-video.mp4");
        assert_eq!(critical, group("D-save.sav"));
        let expected = [
            (critical, Layer::Critical),
            (group("B-video.mkv"), Layer::Light),
            (group("C-default.bin"), Layer::Standard),
        ];
        for (id, layer) in expected {
            assert_eq!(
                layout.generation.as_ref().unwrap().groups[id].layer(),
                Some(layer)
            );
            let span = &layout.regions.groups[id];
            assert_eq!(span.r, layer.repairs(span.k));
        }

        let span = &layout.regions.groups[critical];
        let mut writer = File::options().read(true).write(true).open(&path)?;
        for symbol in 0..19 {
            writer.seek(SeekFrom::Start(
                (span.source.start + symbol * SYMBOL) as u64,
            ))?;
            let mut byte = [0];
            writer.read_exact(&mut byte)?;
            writer.seek(SeekFrom::Current(-1))?;
            writer.write_all(&[byte[0] ^ 0xff])?;
        }
        writer.sync_all()?;
        assert_eq!(archive.verify()?.state(), GroupState::Recovered);
        let restored = work.path().join("restored");
        archive.extract_directory(&restored)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            assert_eq!(
                fs::read(entry.path())?,
                fs::read(restored.join(entry.file_name()))?
            );
        }
        let healed = work.path().join("healed.holo");
        archive.heal(&healed)?;
        let mut copy = Archive::open(File::open(healed)?)?;
        assert_eq!(copy.protection(), Some(Protection::Chameleon));
        assert_eq!(copy.verify()?.state(), GroupState::Intact);
        Ok(())
    }

    #[test]
    fn snapshot_promotes_imported_payloads_without_changing_the_old_version() -> io::Result<()> {
        let work = tempfile::tempdir()?;
        let source = work.path().join("project");
        fs::create_dir(&source)?;
        let bytes = vec![93; 3 * CHUNK_MAX];
        fs::write(source.join("video.mp4"), &bytes)?;
        let path = work.path().join("timeline.holo");
        pack_path_with_options(
            &source,
            &path,
            PackOptions {
                container: Container::V08(Protection::Chameleon),
                ..PackOptions::default()
            },
        )?;
        fs::rename(source.join("video.mp4"), source.join("database.sqlite"))?;
        crate::archive::add_snapshot(&path, &source, None)?;
        for (id, layer, name) in [
            (1, Layer::Light, "video.mp4"),
            (2, Layer::Critical, "database.sqlite"),
        ] {
            let mut generation = crate::archive::open_snapshot(&path, id, None)?;
            let layout = generation.split.as_ref().unwrap();
            let file = generation.manifest.entries[0].file.as_ref().unwrap();
            for &chunk in &file.chunks {
                let group = layout.location[chunk].0;
                assert_eq!(
                    layout.generation.as_ref().unwrap().groups[group].layer(),
                    Some(layer)
                );
            }
            let output = work.path().join(format!("restored-{id}"));
            generation.extract_directory(&output)?;
            assert_eq!(fs::read(output.join(name))?, bytes);
        }
        Ok(())
    }

    #[test]
    fn a_removed_entry_is_still_repaired_in_its_historical_snapshot() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let (bytes, path) = fixture(root.path(), Container::V08(Protection::Normal))?;
        let mut old = Archive::open(File::open(&path)?)?;
        let offset = old.split.as_ref().unwrap().regions.groups[0].source.start as u64;
        let folder = root.path().join("updated");
        fs::create_dir(&folder)?;
        fs::write(folder.join("new.txt"), b"replacement folder")?;
        crate::archive::add_snapshot(&path, &folder, None)?;
        let mut file = File::options().read(true).write(true).open(&path)?;
        file.seek(SeekFrom::Start(offset))?;
        let mut byte = [0];
        file.read_exact(&mut byte)?;
        file.seek(SeekFrom::Start(offset))?;
        file.write_all(&[byte[0] ^ 0xff])?;
        file.sync_all()?;
        old = crate::archive::open_snapshot(&path, 1, None)?;
        assert_eq!(old.verify()?.state(), GroupState::Recovered);
        let restored = root.path().join("restored");
        old.extract_directory(&restored)?;
        assert_eq!(fs::read(restored.join("file.bin"))?, bytes);
        Ok(())
    }

    #[test]
    fn append_references_old_chunks_and_recovers_an_affected_group() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let (mut bytes, path) = fixture(root.path(), Container::V07(Protection::Normal))?;
        let base_bytes = fs::read(&path)?;
        let mut original = Archive::open(File::open(&path)?)?;
        let changed_at = 30_000;
        let old_byte = bytes[changed_at as usize];
        bytes[changed_at as usize] ^= 0xff;
        let new_byte = bytes[changed_at as usize];
        let mut change = Change {
            bytes,
            changed_at,
            read: 0,
        };
        let mut file = File::options().read(true).write(true).open(&path)?;
        let mut writer = Writer::new(
            &mut file,
            &original.manifest,
            original.split.as_ref().unwrap(),
            original.end,
            false,
        )?;
        let edited = writer.change("file.bin", Some(0), change.bytes.len() as u64, &mut change)?;
        writer.entry("file.bin".into(), Some(edited))?;
        let (prepared, file) = writer.prepare()?;
        assert!((1..=CHUNK_MAX).contains(&change.read));
        let mut before_footer = Archive::open(File::open(&path)?)?;
        assert_eq!(before_footer.format_version(), 7);
        assert_eq!(at(&mut before_footer, changed_at)?, old_byte);
        let end = prepared.publish(file)?;
        file.sync_all()?;
        assert!(end - original.end < (2 * CHUNK_MAX) as u64);
        assert_eq!(&fs::read(&path)?[..base_bytes.len()], base_bytes);

        let mut fresh = Archive::open(File::open(&path)?)?;
        assert_eq!(fresh.format_version(), 8);
        assert_eq!(at(&mut original, changed_at)?, old_byte);
        assert_eq!(at(&mut fresh, changed_at)?, new_byte);
        assert_eq!(fresh.verify()?.state(), GroupState::Intact);

        let layout = fresh.split.as_ref().unwrap();
        let group = layout
            .generation
            .as_ref()
            .unwrap()
            .groups
            .iter()
            .position(|group| group.is_added())
            .unwrap();
        let span = &layout.regions.groups[group];
        let mut damaged = fs::read(&path)?;
        damaged[span.source.start] ^= 0xff;
        damaged[span.parity.end] ^= 0xff;
        damaged[prepared.footer.meta] ^= 0xff;
        let damaged_path = root.path().join("damaged.holo");
        fs::write(&damaged_path, damaged)?;
        let mut recovered = Archive::open(File::open(damaged_path)?)?;
        assert_eq!(at(&mut recovered, changed_at)?, new_byte);
        assert_eq!(recovered.verify()?.state(), GroupState::Recovered);
        let healed = root.path().join("healed.holo");
        recovered.heal(&healed)?;
        let mut copy = Archive::open(File::open(healed)?)?;
        assert_eq!(copy.verify()?.state(), GroupState::Intact);
        assert_eq!(at(&mut copy, changed_at)?, new_byte);
        Ok(())
    }

    #[test]
    fn torn_tail_keeps_the_previous_standalone_generation() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let (mut bytes, path) = fixture(root.path(), Container::V08(Protection::Normal))?;
        let old = bytes[0];
        bytes[0] ^= 0xff;
        let new = bytes[0];
        let mut change = Change {
            bytes,
            changed_at: 0,
            read: 0,
        };
        let original = Archive::open(File::open(&path)?)?;
        let mut file = File::options().read(true).write(true).open(&path)?;
        let mut writer = Writer::new(
            &mut file,
            &original.manifest,
            original.split.as_ref().unwrap(),
            original.end,
            false,
        )?;
        let edited = writer.change("file.bin", Some(0), change.bytes.len() as u64, &mut change)?;
        writer.entry("file.bin".into(), Some(edited))?;
        let (prepared, file) = writer.prepare()?;
        file.seek(SeekFrom::Start(prepared.footer.start as u64))?;
        let footer = prepared.footer.encode();
        file.write_all(&footer[..FOOTER - 1])?;
        file.sync_all()?;
        let mut prior = Archive::open(File::open(&path)?)?;
        assert_eq!(prior.end, original.end);
        assert_eq!(at(&mut prior, 0)?, old);

        prepared.publish(file)?;
        file.sync_all()?;
        let mut last = Archive::open(File::open(&path)?)?;
        assert_eq!(
            last.split
                .as_ref()
                .unwrap()
                .generation
                .as_ref()
                .unwrap()
                .depth,
            1
        );
        assert_eq!(at(&mut last, 0)?, new);
        Ok(())
    }

    #[test]
    fn periodic_checkpoint_bounds_the_number_of_required_manifest_deltas() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("file.holo");
        let source = root.path().join("file.bin");
        fs::write(&source, [0; 64])?;
        pack_path_with_options(
            &source,
            &path,
            PackOptions {
                container: Container::V08(Protection::Normal),
                ..PackOptions::default()
            },
        )?;
        for generation in 1..=(MAX_DEPTH + 2) {
            let old = Archive::open(File::open(&path)?)?;
            let mut file = File::options().read(true).write(true).open(&path)?;
            let mut writer = Writer::new(
                &mut file,
                &old.manifest,
                old.split.as_ref().unwrap(),
                old.end,
                false,
            )?;
            let mut data = Change {
                bytes: vec![generation as u8; 64],
                changed_at: 0,
                read: 0,
            };
            let edited = writer.change("file.bin", Some(0), 64, &mut data)?;
            writer.entry("file.bin".into(), Some(edited))?;
            let (prepared, file) = writer.prepare()?;
            prepared.publish(file)?;
            let mut loaded = Archive::open(File::open(&path)?)?;
            let depth = loaded
                .split
                .as_ref()
                .unwrap()
                .generation
                .as_ref()
                .unwrap()
                .depth;
            assert_eq!(depth, generation % (MAX_DEPTH + 1));
            assert_eq!(at(&mut loaded, 0)?, generation as u8);
        }
        Ok(())
    }

    #[test]
    fn entry_commands_keep_the_writable_format() -> io::Result<()> {
        use crate::archive::{patch_entry, replace_entry};

        let root = tempfile::tempdir()?;
        let (_, path) = fixture(root.path(), Container::V08(Protection::Normal))?;
        let before = fs::metadata(&path)?.len();
        let patch = root.path().join("patch.bin");
        fs::write(&patch, b"HOLO")?;
        patch_entry(&path, "file.bin", 91_233, &patch, None)?;
        let mut archive = Archive::open(File::open(&path)?)?;
        assert_eq!(archive.format_version(), 8);
        assert!(archive.end - before < 128 * 1024);
        let mut bytes = [0; 4];
        assert_eq!(archive.read_range("file.bin", 91_233, &mut bytes)?, 4);
        assert_eq!(&bytes, b"HOLO");
        drop(archive);

        replace_entry(&path, "file.bin", &patch, None)?;
        let mut archive = Archive::open(File::open(path)?)?;
        assert_eq!(archive.format_version(), 8);
        assert_eq!(archive.read_range("file.bin", 0, &mut bytes)?, 4);
        assert_eq!(&bytes, b"HOLO");
        assert_eq!(archive.verify()?.state(), GroupState::Intact);
        Ok(())
    }

    // The child uses the production first-record writer and stops inside its actual write.
    struct PausedPublication<'a> {
        file: &'a mut File,
        ready: std::path::PathBuf,
        bytes: usize,
    }

    impl Seek for PausedPublication<'_> {
        fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
            self.file.seek(position)
        }
    }

    impl Write for PausedPublication<'_> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.file.write_all(&bytes[..bytes.len().min(self.bytes)])?;
            self.file.sync_all()?;
            fs::write(&self.ready, [])?;
            loop {
                std::thread::park();
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            self.file.flush()
        }
    }

    #[test]
    fn process_killed_during_publication_keeps_a_complete_generation() -> io::Result<()> {
        use std::process::Command;
        use std::time::{Duration, Instant};

        const ROOT: &str = "HOLO_INTERNAL_TEST_PUBLICATION_ROOT";
        const COMPLETE: &str = "HOLO_INTERNAL_TEST_COMPLETE_RECORD";
        if let Some(root) = std::env::var_os(ROOT) {
            let root = std::path::PathBuf::from(root);
            let path = root.join("file.holo");
            let old = Archive::open(File::open(&path)?)?;
            let mut edited = fs::read(root.join("file.bin"))?;
            edited[0] ^= 0xff;
            let size = edited.len() as u64;
            let mut change = Change {
                bytes: edited,
                changed_at: 0,
                read: 0,
            };
            let mut file = File::options().read(true).write(true).open(path)?;
            let mut writer = Writer::new(
                &mut file,
                &old.manifest,
                old.split.as_ref().unwrap(),
                old.end,
                false,
            )?;
            let entry = writer.change("file.bin", Some(0), size, &mut change)?;
            writer.entry("file.bin".into(), Some(entry))?;
            let (prepared, file) = writer.prepare()?;
            prepared.publish_primary(&mut PausedPublication {
                file,
                ready: root.join("record-synced"),
                bytes: if std::env::var_os(COMPLETE).is_some() {
                    FOOTER
                } else {
                    FOOTER / 2
                },
            })?;
            unreachable!("the child pauses inside publication");
        }

        for container in [
            Container::V07(Protection::Normal),
            Container::V08(Protection::Normal),
        ] {
            for complete in [false, true] {
                let root = tempfile::tempdir()?;
                let (bytes, path) = fixture(root.path(), container)?;
                let prior = fs::metadata(&path)?.len();
                let ready = root.path().join("record-synced");
                let mut command = Command::new(std::env::current_exe()?);
                command
                    .arg("--exact")
                    .arg("archive::split::generations::tests::process_killed_during_publication_keeps_a_complete_generation")
                    .env(ROOT, root.path())
                    .env_remove(COMPLETE);
                if complete {
                    command.env(COMPLETE, "1");
                }
                let mut child = command.spawn()?;
                let deadline = Instant::now() + Duration::from_secs(20);
                let staged = loop {
                    if ready.is_file() {
                        break true;
                    }
                    if child.try_wait()?.is_some() || Instant::now() >= deadline {
                        break false;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                };
                let killed = child.kill();
                let status = child.wait()?;
                assert!(staged, "child never reached publication: {status}");
                killed?;
                assert!(!status.success());

                let mut recovered = Archive::open(File::open(&path)?)?;
                assert_eq!(recovered.end > prior, complete);
                assert_eq!(
                    at(&mut recovered, 0)?,
                    if complete { bytes[0] ^ 0xff } else { bytes[0] }
                );
                assert_eq!(recovered.verify()?.state(), GroupState::Recovered);
                drop(recovered);

                let patch = root.path().join("retry.bin");
                fs::write(&patch, [0x33])?;
                crate::archive::patch_entry(&path, "file.bin", 0, &patch, None)?;
                let mut published = Archive::open(File::open(path)?)?;
                assert_eq!(at(&mut published, 0)?, 0x33);
                assert_eq!(published.verify()?.state(), GroupState::Intact);
            }
        }
        Ok(())
    }
}
