//! Bench pack front end: the production walk order, chunking, deduplication and block routing,
//! with an optional delta stage. The containers only differ in how they store this plan.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::Path;

use fastcdc::v2020::FastCDC;

use super::delta::{DeltaEncoder, Policy};
use crate::archive::codec::{BlockEncoder, Codec, Coding, packed_signature};
use crate::archive::{CHUNK_AVG, CHUNK_MAX, CHUNK_MIN, invalid};

/// Bench-only codec ID: a Zstd frame that uses the content of its base chunk as a dictionary.
pub(super) const DELTA: u16 = 6;

pub(super) struct Chunk {
    pub hash: blake3::Hash,
    pub size: usize,
    pub codec: u16,
    pub base: Option<usize>,
    pub payload: Vec<u8>,
}

#[derive(Clone)]
pub(super) struct File {
    pub size: u64,
    pub hash: blake3::Hash,
    pub chunks: Vec<usize>,
}

#[derive(Clone)]
pub(super) struct Entry {
    pub path: String,
    pub file: Option<File>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct DeltaStats {
    pub trials: usize,
    pub chosen: usize,
    pub saved: usize,
    pub deepest: u8,
}

pub(super) struct Plan {
    pub folder: bool,
    pub entries: Vec<Entry>,
    pub chunks: Vec<Chunk>,
    pub delta: DeltaStats,
}

impl Plan {
    pub fn payload_bytes(&self) -> usize {
        self.chunks.iter().map(|chunk| chunk.payload.len()).sum()
    }
}

pub(super) fn tag(coding: Coding) -> u16 {
    match coding.tag() {
        Codec::Id(id) => id,
        Codec::Legacy(_) => unreachable!("new chunks use codec IDs"),
    }
}

struct Builder {
    encoder: BlockEncoder<'static>,
    delta: Option<DeltaEncoder>,
    ids: HashMap<blake3::Hash, usize>,
    chunks: Vec<Chunk>,
    entries: Vec<Entry>,
    /// Every source file read so far, so delta bases need no copies.
    sources: Vec<Vec<u8>>,
    /// The source file and byte range of each stored chunk.
    origins: Vec<(usize, Range<usize>)>,
}

/// Plan `input` as the CLI packs it: automatic structured compression and no dictionary.
pub(super) fn plan(input: &Path, policy: Option<Policy>) -> io::Result<Plan> {
    let folder = fs::metadata(input)?.is_dir();
    let mut encoder = BlockEncoder::new(None, 3)?;
    encoder.structured = true;
    let mut builder = Builder {
        encoder,
        delta: policy.map(DeltaEncoder::new).transpose()?,
        ids: HashMap::new(),
        chunks: Vec::new(),
        entries: Vec::new(),
        sources: Vec::new(),
        origins: Vec::new(),
    };
    if folder {
        builder.walk(input, "")?;
    } else {
        let name = input
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| invalid("source filename must be valid UTF-8"))?
            .to_owned();
        let file = builder.file(&name, fs::read(input)?)?;
        builder.entries.push(Entry {
            path: name,
            file: Some(file),
        });
    }
    let delta = builder
        .delta
        .as_ref()
        .map_or_else(DeltaStats::default, |delta| DeltaStats {
            trials: delta.trials,
            chosen: delta.chosen,
            saved: delta.saved,
            deepest: delta.deepest(),
        });
    Ok(Plan {
        folder,
        entries: builder.entries,
        chunks: builder.chunks,
        delta,
    })
}

impl Builder {
    fn walk(&mut self, directory: &Path, prefix: &str) -> io::Result<()> {
        let mut children = Vec::new();
        for child in fs::read_dir(directory)? {
            let child = child?;
            let regular = child.file_type()?.is_file();
            let name = child
                .file_name()
                .into_string()
                .map_err(|_| invalid("source filename must be valid UTF-8"))?;
            children.push((name, regular));
        }
        children.sort_unstable();
        for (name, regular) in children {
            let path = directory.join(&name);
            let relative = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            if regular {
                let file = self.file(&relative, fs::read(&path)?)?;
                self.entries.push(Entry {
                    path: relative,
                    file: Some(file),
                });
            } else {
                self.entries.push(Entry {
                    path: relative.clone(),
                    file: None,
                });
                self.walk(&path, &relative)?;
            }
        }
        Ok(())
    }

    fn file(&mut self, path: &str, data: Vec<u8>) -> io::Result<File> {
        let source = self.sources.len();
        let cuts: Vec<_> = FastCDC::new(&data, CHUNK_MIN, CHUNK_AVG, CHUNK_MAX)
            .map(|cut| cut.offset..cut.offset + cut.length)
            .collect();
        let mut file = File {
            size: data.len() as u64,
            hash: blake3::hash(&data),
            chunks: Vec::with_capacity(cuts.len()),
        };
        let packed = cuts
            .first()
            .is_some_and(|first| packed_signature(&data[first.clone()]));
        self.sources.push(data);
        for cut in cuts {
            let previous = file.chunks.last().copied();
            let id = self.store(path, source, cut, packed, previous)?;
            file.chunks.push(id);
        }
        Ok(file)
    }

    fn store(
        &mut self,
        path: &str,
        source: usize,
        range: Range<usize>,
        packed: bool,
        previous: Option<usize>,
    ) -> io::Result<usize> {
        let Self {
            encoder,
            delta,
            ids,
            chunks,
            sources,
            origins,
            ..
        } = self;
        let data = &sources[source][range.clone()];
        let hash = blake3::hash(data);
        if let Some(&id) = ids.get(&hash) {
            return Ok(id);
        }
        let id = chunks.len();
        let (coding, payload) = encoder.encode(path, data, packed)?;
        let mut chunk = Chunk {
            hash,
            size: data.len(),
            codec: tag(coding),
            base: None,
            payload: payload.into_owned(),
        };
        if let Some(delta) = delta
            && let Some((base, encoded)) = delta.encode(
                id,
                data,
                coding != Coding::Raw,
                chunk.payload.len(),
                previous,
                |base| {
                    let (file, range) = &origins[base];
                    &sources[*file][range.clone()]
                },
            )?
        {
            chunk.codec = DELTA;
            chunk.base = Some(base);
            chunk.payload = encoded;
        }
        chunks.push(chunk);
        ids.insert(hash, id);
        origins.push((source, range));
        Ok(id)
    }
}
