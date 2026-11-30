//! The v0.5 container as the release writes it: shared RaptorQ groups of 1,102-byte capsules,
//! then the JSON manifest and the footer. The bench adds an optional `base` field for delta
//! chunks. Without delta chunks the bytes match `pack_path_with_options`, which the bench checks.

use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::plan::{Entry, File, Plan};
use super::restore::{ChunkInfo, Payloads};
use crate::archive::codec::Codec;
use crate::archive::manifest::{Chunk as ManifestChunk, MAX_MANIFEST};
use crate::archive::protection::{DRIFT, contiguous, recover};
use crate::archive::shared::{self, Layout, Reads};
use crate::archive::{FOOTER_SIZE, GroupState, HEADER, invalid, manifest_span};
use crate::{CAPSULE, MAX_INPUT, SYMBOL, pack, protected_len};

#[derive(Serialize, Deserialize)]
struct Manifest {
    folder: bool,
    chunks: Vec<JsonChunk>,
    entries: Vec<JsonEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dictionary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    protection_groups: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize)]
struct JsonChunk {
    offset: u64,
    stored: usize,
    size: usize,
    codec: u16,
    hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    payload_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base: Option<usize>,
}

#[derive(Serialize, Deserialize)]
struct JsonEntry {
    path: String,
    file: Option<JsonFile>,
}

#[derive(Serialize, Deserialize)]
struct JsonFile {
    size: u64,
    hash: String,
    chunks: Vec<usize>,
}

/// Where the regions of a written archive are, for the damage matrix.
pub(super) struct Regions {
    /// Capsule ranges of each group: source capsules first, then repair capsules.
    pub groups: Vec<(Range<usize>, Range<usize>)>,
    pub manifest: Range<usize>,
    pub footer: Range<usize>,
}

pub(super) fn write(plan: &Plan) -> io::Result<(Vec<u8>, Regions)> {
    let mut output = HEADER.to_vec();
    let mut chunks = Vec::with_capacity(plan.chunks.len());
    let mut digests = Vec::new();
    let mut groups = Vec::new();
    let mut group = Vec::new();
    let mut logical = HEADER.len() as u64;
    let mut seal = |group: &mut Vec<u8>, output: &mut Vec<u8>| -> io::Result<()> {
        if !group.is_empty() {
            let start = output.len();
            digests.push(blake3::hash(group).to_hex().to_string());
            output.extend(pack(group)?);
            let source = group.len().div_ceil(SYMBOL) * CAPSULE;
            groups.push((start..start + source, start + source..output.len()));
            group.clear();
        }
        Ok(())
    };
    for chunk in &plan.chunks {
        let payload = &chunk.payload;
        chunks.push(JsonChunk {
            offset: logical,
            stored: payload.len(),
            size: chunk.size,
            codec: chunk.codec,
            hash: chunk.hash.to_hex().to_string(),
            payload_hash: Some(blake3::hash(payload).to_hex().to_string()),
            base: chunk.base,
        });
        logical += protected_len(payload.len()) as u64;
        if group.len() + payload.len() > MAX_INPUT {
            seal(&mut group, &mut output)?;
        }
        group.extend_from_slice(payload);
    }
    seal(&mut group, &mut output)?;
    let manifest = Manifest {
        folder: plan.folder,
        chunks,
        entries: plan
            .entries
            .iter()
            .map(|entry| JsonEntry {
                path: entry.path.clone(),
                file: entry.file.as_ref().map(|file| JsonFile {
                    size: file.size,
                    hash: file.hash.to_hex().to_string(),
                    chunks: file.chunks.clone(),
                }),
            })
            .collect(),
        dictionary: None,
        protection_groups: Some(digests),
    };
    let json = serde_json::to_vec(&manifest).map_err(io::Error::other)?;
    let manifest_offset = output.len();
    for segment in json.chunks(MAX_INPUT) {
        output.extend(pack(segment)?);
    }
    let footer_offset = output.len();
    let mut footer = [0; FOOTER_SIZE];
    footer[..6].copy_from_slice(HEADER);
    footer[6..14].copy_from_slice(&(manifest_offset as u64).to_le_bytes());
    footer[14..18].copy_from_slice(&(json.len() as u32).to_le_bytes());
    footer[18..].copy_from_slice(blake3::hash(&json).as_bytes());
    output.extend(pack(&footer)?);
    let regions = Regions {
        groups,
        manifest: manifest_offset..footer_offset,
        footer: footer_offset..output.len(),
    };
    Ok((output, regions))
}

pub(super) struct Reader<R> {
    source: R,
    end: u64,
    chunks: Vec<ManifestChunk>,
    pub info: Vec<ChunkInfo>,
    pub entries: Vec<Entry>,
    layout: Layout,
    reads: Reads,
    highest: Option<usize>,
    pub read_ahead: bool,
}

fn digest(hex: &str) -> io::Result<blake3::Hash> {
    blake3::Hash::from_hex(hex).map_err(|error| invalid(error.to_string()))
}

impl<R: Read + Seek> Reader<R> {
    pub fn open(mut source: R) -> io::Result<Self> {
        let end = source.seek(SeekFrom::End(0))?;
        let guess = end
            .checked_sub(protected_len(FOOTER_SIZE) as u64)
            .ok_or_else(|| invalid("archive is missing its footer"))?;
        let plausible = |bytes: &[u8]| {
            let offset = u64::from_le_bytes(bytes[6..14].try_into().unwrap());
            let size = u32::from_le_bytes(bytes[14..18].try_into().unwrap()) as usize;
            bytes.starts_with(HEADER)
                && (1..=MAX_MANIFEST).contains(&size)
                && offset >= HEADER.len() as u64
                && offset
                    .checked_add(manifest_span(size))
                    .is_some_and(|logical| logical.abs_diff(guess) <= DRIFT)
        };
        let (footer, _) = recover(
            &mut source,
            end,
            &contiguous(guess, FOOTER_SIZE),
            FOOTER_SIZE,
            None,
            plausible,
        )?
        .required("footer")?;
        let manifest_offset = u64::from_le_bytes(footer[6..14].try_into().unwrap());
        let size = u32::from_le_bytes(footer[14..18].try_into().unwrap()) as usize;
        let mut canonical = Vec::with_capacity(size);
        let mut offset = manifest_offset;
        while canonical.len() < size {
            let part = (size - canonical.len()).min(MAX_INPUT);
            let (bytes, _) = recover(
                &mut source,
                end,
                &contiguous(offset, part),
                part,
                None,
                |_| true,
            )?
            .required("manifest")?;
            canonical.extend(bytes);
            offset += protected_len(part) as u64;
        }
        if blake3::hash(&canonical).as_bytes()[..] != footer[18..] {
            return Err(invalid("manifest root hash mismatch"));
        }
        let manifest: Manifest =
            serde_json::from_slice(&canonical).map_err(|error| invalid(error.to_string()))?;
        let mut chunks = Vec::with_capacity(manifest.chunks.len());
        let mut info = Vec::with_capacity(manifest.chunks.len());
        for chunk in manifest.chunks {
            info.push(ChunkInfo {
                hash: digest(&chunk.hash)?,
                size: chunk.size,
                codec: chunk.codec,
                base: chunk.base,
            });
            chunks.push(ManifestChunk {
                offset: chunk.offset,
                stored: chunk.stored,
                size: chunk.size,
                codec: Codec::Id(chunk.codec),
                hash: chunk.hash,
                payload_hash: chunk.payload_hash,
                base: None,
            });
        }
        let entries = manifest
            .entries
            .into_iter()
            .map(|entry| {
                let file = entry
                    .file
                    .map(|file| {
                        Ok::<_, io::Error>(File {
                            size: file.size,
                            hash: digest(&file.hash)?,
                            chunks: file.chunks,
                        })
                    })
                    .transpose()?;
                Ok(Entry {
                    path: entry.path,
                    file,
                })
            })
            .collect::<io::Result<_>>()?;
        let layout = Layout::new(
            &chunks,
            manifest.protection_groups.as_deref().unwrap_or_default(),
            manifest_offset,
        )?;
        Ok(Self {
            source,
            end,
            chunks,
            info,
            entries,
            layout,
            reads: Reads::default(),
            highest: None,
            read_ahead: true,
        })
    }
}

impl<R: Read + Seek> Reader<R> {
    /// Rebuild every group from all its capsules, as `verify` does, and report the worst state.
    pub fn verify(&mut self) -> io::Result<GroupState> {
        let mut state = GroupState::Intact;
        for group in &self.layout.groups {
            match group.recover(&mut self.source, self.end)?.health.state {
                GroupState::Missing => return Ok(GroupState::Missing),
                GroupState::Recovered => state = GroupState::Recovered,
                GroupState::Intact => {}
            }
        }
        Ok(state)
    }
}

impl<R: Read + Seek> Payloads for Reader<R> {
    fn payload(&mut self, id: usize, recover: bool) -> io::Result<Option<Vec<u8>>> {
        // The first read already verifies the payload digest and rebuilds its group if needed.
        if recover {
            return Ok(None);
        }
        let ahead = self.read_ahead && self.highest.is_some_and(|highest| id == highest + 1);
        self.highest = self.highest.max(Some(id));
        let outcome = shared::read_chunk(
            &mut self.source,
            self.end,
            &self.layout,
            id,
            &self.chunks[id],
            &mut self.reads,
            ahead,
        )?;
        Ok(outcome.bytes)
    }
}
