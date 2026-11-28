use std::fs::{self, File};
use std::io::{Cursor, Read, Seek, SeekFrom};

use serde::{Deserialize, Serialize};

use super::*;
use crate::archive::codec::BlockDecoder;
use crate::archive::manifest::Manifest;
use crate::archive::writer::pack_v04 as pack_path;
use crate::archive::{Archive, decode_chunk, invalid};
use crate::{CAPSULE, MAX_INPUT, pack, parse_capsule, unpack};

const HEADER: &[u8] = b"HOLO\x00\xF1";
const SYMBOL: usize = 1024;
const FOOTER_SIZE: usize = 6 + 8 + 4 + 32;

#[derive(Serialize, Deserialize)]
struct Group {
    position: u64,
    length: usize,
    hash: [u8; 32],
}

#[derive(Serialize, Deserialize)]
struct Location {
    group: usize,
    start: usize,
}

#[derive(Serialize, Deserialize)]
struct Index {
    manifest: Manifest,
    groups: Vec<Group>,
    locations: Vec<Location>,
}

fn append_group(
    output: &mut Vec<u8>,
    groups: &mut Vec<Group>,
    current: &mut Vec<u8>,
) -> io::Result<()> {
    if current.is_empty() {
        return Ok(());
    }
    groups.push(Group {
        position: output.len() as u64,
        length: current.len(),
        hash: *blake3::hash(current).as_bytes(),
    });
    output.extend(pack(current)?);
    current.clear();
    Ok(())
}

fn regroup(mut base: Archive<impl Read + Seek>, limit: usize) -> io::Result<Vec<u8>> {
    let mut output = HEADER.to_vec();
    let mut groups = Vec::new();
    let mut locations = Vec::new();
    let mut current = Vec::new();
    let (manifest, mut reader) = base.parts();
    for id in 0..manifest.chunks.len() {
        let (payload, _) = reader.recover(id)?.required("block")?;
        if current.len() + payload.len() > limit {
            append_group(&mut output, &mut groups, &mut current)?;
        }
        locations.push(Location {
            group: groups.len(),
            start: current.len(),
        });
        current.extend(payload);
    }
    append_group(&mut output, &mut groups, &mut current)?;
    let index = Index {
        manifest: base.manifest,
        groups,
        locations,
    };
    let bytes = serde_json::to_vec(&index).map_err(io::Error::other)?;
    let start = output.len() as u64;
    for segment in bytes.chunks(MAX_INPUT) {
        output.extend(pack(segment)?);
    }
    let mut footer = HEADER.to_vec();
    footer.extend(start.to_le_bytes());
    footer.extend((bytes.len() as u32).to_le_bytes());
    footer.extend(blake3::hash(&bytes).as_bytes());
    output.extend(pack(&footer)?);
    Ok(output)
}

struct Shared<R> {
    input: R,
    index: Index,
    read: usize,
    recoveries: usize,
    cached: Option<(usize, Vec<u8>)>,
    data_end: u64,
}

impl<R: Read + Seek> Shared<R> {
    fn open(mut input: R) -> io::Result<Self> {
        let end = input.seek(SeekFrom::End(0))?;
        let footer_pos = end
            .checked_sub(protected_len(FOOTER_SIZE) as u64)
            .ok_or_else(|| invalid("missing experimental footer"))?;
        let mut frame = vec![0; protected_len(FOOTER_SIZE)];
        input.seek(SeekFrom::Start(footer_pos))?;
        input.read_exact(&mut frame)?;
        let footer = unpack(&frame)?;
        if footer.len() != FOOTER_SIZE || !footer.starts_with(HEADER) {
            return Err(invalid("invalid experimental footer"));
        }
        let offset = u64::from_le_bytes(footer[6..14].try_into().unwrap());
        let size = u32::from_le_bytes(footer[14..18].try_into().unwrap()) as usize;
        if offset < HEADER.len() as u64 || !(1..=16 * 1024 * 1024).contains(&size) {
            return Err(invalid("invalid experimental index bounds"));
        }
        input.seek(SeekFrom::Start(offset))?;
        let mut bytes = Vec::with_capacity(size);
        while bytes.len() < size {
            let len = (size - bytes.len()).min(MAX_INPUT);
            frame.resize(protected_len(len), 0);
            if input.stream_position()?.saturating_add(frame.len() as u64) > footer_pos {
                return Err(invalid("experimental index overlaps footer"));
            }
            input.read_exact(&mut frame)?;
            let piece = unpack(&frame)?;
            if piece.len() != len {
                return Err(invalid("experimental index segment length mismatch"));
            }
            bytes.extend(piece);
        }
        if input.stream_position()? != footer_pos
            || blake3::hash(&bytes).as_bytes() != &footer[18..]
        {
            return Err(invalid("experimental index hash mismatch"));
        }
        let index: Index =
            serde_json::from_slice(&bytes).map_err(|error| invalid(error.to_string()))?;
        let mut position = HEADER.len() as u64;
        for group in &index.groups {
            if group.position != position || !(1..=MAX_INPUT).contains(&group.length) {
                return Err(invalid("invalid shared protection group"));
            }
            position += protected_len(group.length) as u64;
        }
        if position != offset || index.manifest.chunks.len() != index.locations.len() {
            return Err(invalid("invalid shared data area"));
        }
        let logical_length =
            index
                .manifest
                .chunks
                .iter()
                .try_fold(HEADER.len() as u64, |position, chunk| {
                    if chunk.stored == 0 || chunk.stored > MAX_INPUT {
                        return Err(invalid("invalid protected payload length"));
                    }
                    Ok(position + protected_len(chunk.stored) as u64)
                })?;
        index.manifest.validate(logical_length, 4)?;
        for (chunk, location) in index.manifest.chunks.iter().zip(&index.locations) {
            let group = index
                .groups
                .get(location.group)
                .ok_or_else(|| invalid("invalid shared group ID"))?;
            if location
                .start
                .checked_add(chunk.stored)
                .is_none_or(|end| end > group.length)
            {
                return Err(invalid("invalid shared payload extent"));
            }
        }
        Ok(Self {
            input,
            index,
            read: 0,
            recoveries: 0,
            cached: None,
            data_end: offset,
        })
    }

    fn payload(&mut self, id: usize) -> io::Result<Vec<u8>> {
        let location = &self.index.locations[id];
        let group_id = location.group;
        let group = &self.index.groups[group_id];
        let start = location.start;
        let stop = start + self.index.manifest.chunks[id].stored;
        if let Some((cached, bytes)) = &self.cached
            && *cached == group_id
        {
            return Ok(bytes[start..stop].to_vec());
        }
        let first = start / SYMBOL;
        let last = (stop - 1) / SYMBOL;
        let mut capsules = vec![0; (last - first + 1) * CAPSULE];
        self.input
            .seek(SeekFrom::Start(group.position + (first * CAPSULE) as u64))?;
        self.input.read_exact(&mut capsules)?;
        self.read += capsules.len();
        let mut buffer = Vec::new();
        for (index, bytes) in capsules.as_chunks::<CAPSULE>().0.iter().enumerate() {
            let Some(capsule) = parse_capsule(bytes) else {
                break;
            };
            if capsule.esi != first + index
                || capsule.identity.len != group.length
                || capsule.identity.digest != group.hash
            {
                break;
            }
            buffer.extend_from_slice(&capsule.packet[4..]);
        }
        let relative = start - first * SYMBOL;
        if buffer.len() > (last - first) * SYMBOL
            && let Some(payload) = buffer.get(relative..relative + stop - start)
            && self.index.manifest.chunks[id].payload_hash.as_deref()
                == Some(blake3::hash(payload).to_hex().as_str())
        {
            return Ok(payload.to_vec());
        }
        let mut frame = vec![0; protected_len(group.length)];
        self.input.seek(SeekFrom::Start(group.position))?;
        self.input.read_exact(&mut frame)?;
        self.read += frame.len();
        self.recoveries += 1;
        let bytes = unpack(&frame)?;
        if bytes.len() != group.length || blake3::hash(&bytes).as_bytes() != &group.hash {
            return Err(invalid("shared protection group hash mismatch"));
        }
        let selected = bytes[start..stop].to_vec();
        if self.index.manifest.chunks[id].payload_hash.as_deref()
            != Some(blake3::hash(&selected).to_hex().as_str())
        {
            return Err(invalid("shared payload hash mismatch"));
        }
        self.cached = Some((group_id, bytes));
        Ok(selected)
    }

    fn extract(&mut self, name: &str, output: &mut impl io::Write) -> io::Result<()> {
        let file = self
            .index
            .manifest
            .entries
            .iter()
            .find(|entry| entry.path == name)
            .and_then(|entry| entry.file.as_ref())
            .ok_or_else(|| invalid("prototype entry missing"))?;
        let ids = file.chunks.clone();
        let hash = file.hash.clone();
        let mut decoder = BlockDecoder::new(self.index.manifest.dictionary.as_deref(), None)?;
        let mut digest = blake3::Hasher::new();
        for id in ids {
            let payload = self.payload(id)?;
            let chunk = decode_chunk(&self.index.manifest.chunks[id], payload, &mut decoder)?;
            digest.update(&chunk);
            output.write_all(&chunk)?;
        }
        if digest.finalize().to_hex().as_str() != hash {
            return Err(invalid("shared entry hash mismatch"));
        }
        Ok(())
    }
}

pub(super) fn corpus(directory: &std::path::Path) -> io::Result<Vec<(&'static str, Vec<u8>)>> {
    let samples = vec![
        ("held-out.log", logs(60_000, 2500, false)),
        ("shifted.log", logs(80_000, 2500, true)),
        ("main.rs", include_bytes!("../../../main.rs").to_vec()),
        ("correlated.txt", correlated(0x939a_5489, 195_000)),
    ];
    fs::create_dir(directory)?;
    for (name, bytes) in &samples {
        fs::write(directory.join(name), bytes)?;
    }
    Ok(samples)
}

#[test]
fn shared_groups_read_selectively_and_repair_source_loss() -> io::Result<()> {
    let temporary = tempfile::tempdir()?;
    let input = temporary.path().join("input");
    let original = temporary.path().join("original.holo");
    let samples = corpus(&input)?;
    pack_path(&input, &original)?;
    for limit in [64 * 1024, MAX_INPUT] {
        let bytes = regroup(Archive::open(File::open(&original)?)?, limit)?;
        let mut clean = Shared::open(Cursor::new(&bytes))?;
        let (name, expected) = samples.iter().find(|(name, _)| *name == "main.rs").unwrap();
        let mut output = Vec::new();
        clean.extract(name, &mut output)?;
        assert_eq!(output, *expected);
        assert!(clean.read < clean.data_end as usize - HEADER.len());
        assert_eq!(clean.recoveries, 0);
        let id = clean
            .index
            .manifest
            .entries
            .iter()
            .find(|entry| entry.path == *name)
            .unwrap()
            .file
            .as_ref()
            .unwrap()
            .chunks[0];
        let location = &clean.index.locations[id];
        let group = &clean.index.groups[location.group];
        let offset = group.position as usize + location.start / SYMBOL * CAPSULE;
        let mut damaged = bytes.clone();
        damaged[offset..offset + CAPSULE].fill(0);
        let mut archive = Shared::open(Cursor::new(damaged))?;
        let mut output = Vec::new();
        let now = Instant::now();
        archive.extract(name, &mut output)?;
        println!(
            "shared {limit} B, selective repair: {} B read, {:.2?}",
            archive.read,
            now.elapsed()
        );
        assert_eq!(output, *expected);
        assert_eq!(archive.recoveries, 1);
    }
    Ok(())
}

struct Counted<R> {
    source: R,
    bytes: usize,
}

impl<R: Read> Read for Counted<R> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let count = self.source.read(output)?;
        self.bytes += count;
        Ok(count)
    }
}

impl<R: Seek> Seek for Counted<R> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.source.seek(position)
    }
}

#[test]
#[ignore = "measure the experimental shared RaptorQ layout"]
fn measure_shared_protection() -> io::Result<()> {
    let temporary = tempfile::tempdir()?;
    let input = temporary.path().join("input");
    let original = temporary.path().join("original.holo");
    let samples = corpus(&input)?;
    pack_path(&input, &original)?;
    let original_bytes = fs::read(&original)?;
    let base = Archive::open(Cursor::new(&original_bytes))?;
    let data_end: usize = HEADER.len()
        + base
            .manifest
            .chunks
            .iter()
            .map(|chunk| protected_len(chunk.stored))
            .sum::<usize>();
    for limit in [0, 64 * 1024, MAX_INPUT] {
        let bytes = if limit == 0 {
            original_bytes.clone()
        } else {
            regroup(Archive::open(Cursor::new(&original_bytes))?, limit)?
        };
        let selective = "main.rs";
        let corpus_len = if limit == 0 {
            data_end
        } else {
            Shared::open(Cursor::new(&bytes))?.data_end as usize
        };
        let slots = (corpus_len - HEADER.len()) / CAPSULE;
        let packed_path = temporary.path().join(format!("profile-{limit}.holo"));
        fs::write(&packed_path, &bytes)?;
        let mut measurements = Vec::new();
        let mut read = 0;
        let groups = if limit == 0 {
            base.manifest.chunks.len()
        } else {
            Shared::open(Cursor::new(&bytes))?.index.groups.len()
        };
        for _ in 0..11 {
            if limit == 0 {
                let mut baseline = Archive::open(Counted {
                    source: File::open(&packed_path)?,
                    bytes: 0,
                })?;
                baseline.source.bytes = 0;
                let (manifest, mut reader) = baseline.parts();
                let file = manifest
                    .entries
                    .iter()
                    .find(|entry| entry.path == selective)
                    .unwrap()
                    .file
                    .as_ref()
                    .unwrap();
                let now = Instant::now();
                reader.decode(file, io::sink())?;
                measurements.push(now.elapsed().as_nanos());
                read = baseline.source.bytes;
            } else {
                let mut reader = Shared::open(File::open(&packed_path)?)?;
                let now = Instant::now();
                reader.extract(selective, &mut io::sink())?;
                measurements.push(now.elapsed().as_nanos());
                read = reader.read;
            }
        }
        measurements.sort_unstable();
        println!(
            "profile {limit:6}: archive {} B, {slots} capsules, {groups} groups, selective {read} B, p50/p95 {:.2}/{:.2} us",
            bytes.len(),
            measurements[5] as f64 / 1000.0,
            measurements[10] as f64 / 1000.0
        );
        for percent in [5, 10, 20, 30] {
            let count = (slots * percent).div_ceil(100);
            for mode in ["spread", "burst", "concentrated"] {
                let concentrated: Vec<_> = if mode != "concentrated" {
                    Vec::new()
                } else if limit == 0 {
                    (0..base.manifest.chunks.len())
                        .flat_map(|id| {
                            crate::archive::protection::chunk_positions(
                                &base.manifest.chunks,
                                id,
                                true,
                            )
                        })
                        .collect()
                } else {
                    (0..slots)
                        .map(|slot| (HEADER.len() + slot * CAPSULE) as u64)
                        .collect()
                };
                let mut success = 0;
                for seed in 1..=12_u32 {
                    let mut random = seed.wrapping_mul(0x9e37_79b9);
                    let mut selected = Vec::new();
                    if mode == "burst" {
                        let start = next(&mut random) as usize % (slots - count + 1);
                        selected.extend(start..start + count);
                    } else if mode == "concentrated" {
                        // Start at the beginning of one logical group and continue into following groups.
                        let start_id = seed as usize
                            % if limit == 0 {
                                base.manifest.chunks.len()
                            } else {
                                Shared::open(Cursor::new(&bytes))?.index.groups.len()
                            };
                        let start = if limit == 0 {
                            base.manifest.chunks[..start_id]
                                .iter()
                                .map(|chunk| protected_len(chunk.stored) / CAPSULE)
                                .sum()
                        } else {
                            let reader = Shared::open(Cursor::new(&bytes))?;
                            (reader.index.groups[start_id].position as usize - HEADER.len())
                                / CAPSULE
                        };
                        selected.extend((0..count).map(|offset| {
                            (concentrated[(start + offset) % slots] as usize - HEADER.len())
                                / CAPSULE
                        }));
                    } else {
                        let mut candidates: Vec<_> = (0..slots).collect();
                        for index in 0..count {
                            let chosen = index + next(&mut random) as usize % (slots - index);
                            candidates.swap(index, chosen);
                        }
                        selected.extend_from_slice(&candidates[..count]);
                    }
                    let mut damaged = bytes.clone();
                    for slot in selected {
                        let offset = HEADER.len() + slot * CAPSULE;
                        damaged[offset..offset + CAPSULE].fill(0);
                    }
                    let verified = if limit == 0 {
                        Archive::open(Cursor::new(damaged))?.verify()?.state()
                            != crate::archive::GroupState::Missing
                    } else {
                        let mut reader = Shared::open(Cursor::new(damaged))?;
                        samples
                            .iter()
                            .all(|(name, _)| reader.extract(name, &mut io::sink()).is_ok())
                    };
                    success += usize::from(verified);
                }
                println!(
                    "{limit:6} {percent:2}% {mode:12}: {success}/12; erased {count} data capsules"
                );
            }
        }
    }
    Ok(())
}
