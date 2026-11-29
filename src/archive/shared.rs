use std::io::{self, Read, Seek, SeekFrom};

use super::manifest::Chunk;
use super::protection::{GroupHealth, GroupState, Outcome, contiguous, recover};
use super::{HEADER, invalid};
use crate::profile::{self, Phase};
use crate::{CAPSULE, MAX_INPUT, SYMBOL, parse_capsule, protected_len};

pub(super) struct Group {
    pub position: u64,
    pub length: usize,
    pub digest: blake3::Hash,
}

pub(super) struct Location {
    pub group: usize,
    start: usize,
}

pub(super) struct Layout {
    pub groups: Vec<Group>,
    pub locations: Vec<Location>,
}

impl Layout {
    pub fn new(chunks: &[Chunk], hashes: &[String], manifest_offset: u64) -> io::Result<Self> {
        let mut groups = Vec::new();
        let mut locations = Vec::with_capacity(chunks.len());
        let mut position = HEADER.len() as u64;
        let mut length = 0;
        let mut push = |length, groups: &mut Vec<Group>| -> io::Result<()> {
            let digest = hashes
                .get(groups.len())
                .and_then(|hash| {
                    blake3::Hash::from_hex(hash)
                        .ok()
                        .filter(|digest| digest.to_hex().as_str() == hash)
                })
                .ok_or_else(|| invalid("invalid or missing protection group digest"))?;
            groups.push(Group {
                position,
                length,
                digest,
            });
            position += protected_len(length) as u64;
            Ok(())
        };
        for chunk in chunks {
            if length + chunk.stored > MAX_INPUT {
                push(length, &mut groups)?;
                length = 0;
            }
            locations.push(Location {
                group: groups.len(),
                start: length,
            });
            length += chunk.stored;
        }
        if length > 0 {
            push(length, &mut groups)?;
        }
        if groups.len() != hashes.len() || position != manifest_offset {
            return Err(invalid(
                "shared protection layout does not match the manifest",
            ));
        }
        Ok(Self { groups, locations })
    }
}

impl Group {
    pub fn recover(&self, source: &mut (impl Read + Seek), end: u64) -> io::Result<Outcome> {
        let _recover = profile::scope(Phase::Recover);
        recover(
            source,
            end,
            &contiguous(self.position, self.length),
            self.length,
            Some(self.digest.as_bytes()),
            |_| true,
        )
    }
}

pub(super) fn read_chunk(
    source: &mut (impl Read + Seek),
    end: u64,
    layout: &Layout,
    id: usize,
    chunk: &Chunk,
    cache: &mut Option<(usize, Outcome)>,
) -> io::Result<Outcome> {
    let location = &layout.locations[id];
    let group = &layout.groups[location.group];
    let start = location.start;
    let stop = start + chunk.stored;
    let expected_hash = chunk
        .payload_hash
        .as_deref()
        .expect("validated shared payload digest");
    let has_expected_hash =
        |payload: &[u8]| blake3::hash(payload).to_hex().as_str() == expected_hash;

    if let Some((cached_id, outcome)) = cache
        && *cached_id == location.group
        && let Some(data) = &outcome.bytes
    {
        let _check = profile::scope(Phase::CapsuleCheck);
        let payload = &data[start..stop];
        let mut health = outcome.health;
        let bytes = has_expected_hash(payload).then(|| payload.to_vec());
        if bytes.is_none() {
            health.state = GroupState::Missing;
        }
        return Ok(Outcome { bytes, health });
    }

    let first = start / SYMBOL;
    let last = (stop - 1) / SYMBOL;
    let expected = last - first + 1;
    let offset = group.position + (first * CAPSULE) as u64;
    let mut frame = vec![0; expected * CAPSULE];
    if offset + frame.len() as u64 <= end {
        profile::time(Phase::ArchiveRead, || {
            source.seek(SeekFrom::Start(offset))?;
            source.read_exact(&mut frame)
        })?;
        let check = profile::scope(Phase::CapsuleCheck);
        let mut payload = Vec::with_capacity(chunk.stored);
        for (index, bytes) in frame.as_chunks::<CAPSULE>().0.iter().enumerate() {
            let Some(capsule) = parse_capsule(bytes) else {
                break;
            };
            let esi = first + index;
            if capsule.esi != esi
                || capsule.identity.len != group.length
                || &capsule.identity.digest != group.digest.as_bytes()
            {
                break;
            }
            let symbol_start = esi * SYMBOL;
            let begin = start.saturating_sub(symbol_start);
            let finish = (stop - symbol_start).min(SYMBOL);
            payload.extend_from_slice(&capsule.packet[4 + begin..4 + finish]);
        }
        let intact = payload.len() == chunk.stored && has_expected_hash(&payload);
        drop(check);
        if intact {
            return Ok(Outcome {
                bytes: Some(payload),
                health: GroupHealth {
                    state: GroupState::Intact,
                    expected,
                    valid: expected,
                    duplicates: 0,
                },
            });
        }
    }
    if cache
        .as_ref()
        .is_none_or(|(cached_id, _)| *cached_id != location.group)
    {
        *cache = Some((location.group, group.recover(source, end)?));
    }
    let (_, outcome) = cache.as_ref().expect("shared recovery recorded an outcome");
    let _check = profile::scope(Phase::CapsuleCheck);
    let bytes = outcome
        .bytes
        .as_ref()
        .map(|data| &data[start..stop])
        .filter(|payload| has_expected_hash(payload))
        .map(<[u8]>::to_vec);
    let mut health = outcome.health;
    if bytes.is_none() {
        health.state = GroupState::Missing;
    }
    Ok(Outcome { bytes, health })
}
