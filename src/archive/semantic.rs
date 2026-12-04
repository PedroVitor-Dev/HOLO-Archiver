use std::io::{self, Read, Seek, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use super::protection::{Outcome, contiguous, recover};
use super::{Archive, HEADER, INDEX_HEADER, invalid, parent, publish_file, require_new};
use crate::{MAX_INPUT, pack};

const MODEL: &str = include_str!("semantic-model.txt");
const TOKENIZER: &str = "unicode-nfkd-alphanumeric-v1";
const WINDOW: usize = 2048;
const MAX_FILE: u64 = 64 * 1024;
const MAX_PASSAGES: usize = 1024;
const MAX_TEXT_TIME: Duration = Duration::from_secs(30);
const MAX_SCAN: u64 = 8 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct IndexDescriptor {
    pub size: usize,
    digest: String,
}

impl IndexDescriptor {
    pub(super) fn for_bytes(bytes: &[u8]) -> Self {
        Self {
            size: bytes.len(),
            digest: blake3::hash(bytes).to_hex().to_string(),
        }
    }
    pub(super) fn new(size: usize, digest: String) -> Self {
        Self { size, digest }
    }

    pub(super) fn digest(&self) -> String {
        self.digest.clone()
    }

    pub(super) fn valid(&self) -> bool {
        (1..=MAX_INPUT).contains(&self.size) && super::codec::check_digest(&self.digest)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Index {
    version: u8,
    model: String,
    tokenizer: String,
    passages: Vec<Passage>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Passage {
    entry: usize,
    offset: u64,
    length: usize,
    features: u64,
}

#[derive(Debug)]
pub struct SemanticHit<'a> {
    pub path: &'a str,
    pub offset: u64,
    pub length: usize,
    pub score: f64,
}

fn model_id() -> String {
    let mut hash = blake3::Hasher::new();
    for line in MODEL.lines() {
        hash.update(line.as_bytes());
        hash.update(b"\n");
    }
    hash.finalize().to_hex().to_string()
}

struct Model(std::collections::HashMap<&'static str, u64>);

impl Model {
    fn new() -> Self {
        let mut words = std::collections::HashMap::new();
        for (feature, line) in MODEL.lines().enumerate() {
            for word in line.split_whitespace() {
                *words.entry(word).or_insert(0) |= 1 << feature;
            }
        }
        Self(words)
    }

    fn embed(&self, text: &str) -> u64 {
        let tokenized: String = text
            .nfkd()
            .filter(|&ch| !unicode_normalization::char::is_combining_mark(ch))
            .flat_map(char::to_lowercase)
            .collect();
        tokenized
            .split(|ch: char| !ch.is_alphanumeric())
            .fold(0, |features, word| {
                features | self.0.get(word).copied().unwrap_or(0)
            })
    }
}

fn supported(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "txt" | "md" | "log" | "csv" | "json" | "jsonl"
        )
    })
}

impl<R: Read + Seek> Archive<R> {
    /// Build an indexed copy. Source text and embeddings are processed locally.
    pub fn write_semantic_index(&mut self, destination: &Path) -> io::Result<usize> {
        if !self.snapshots().is_empty() {
            return Err(invalid(
                "indexing a file with snapshot history would discard its timeline",
            ));
        }
        if self.protection() == Some(super::Protection::Chameleon) {
            return Err(invalid(
                "semantic indexing requires a uniform protection profile",
            ));
        }
        require_new(destination)?;
        if self.shared.is_none() && self.split.is_none() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "indexing requires archive format 0.5, 0.6 or 0.7",
            ));
        }
        let started = Instant::now();
        let model = Model::new();
        let mut passages = Vec::new();
        let mut scanned = 0;
        let (manifest, mut reader) = self.parts();
        for (entry_id, entry) in manifest.entries.iter().enumerate() {
            let Some(file) = &entry.file else { continue };
            if !supported(&entry.path) || file.size > MAX_FILE {
                continue;
            }
            if scanned + file.size > MAX_SCAN || passages.len() == MAX_PASSAGES {
                break;
            }
            scanned += file.size;
            let mut bytes = Vec::with_capacity(file.size as usize);
            reader.decode(file, &mut bytes)?;
            if started.elapsed() >= MAX_TEXT_TIME {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "semantic text indexing exceeded the time budget",
                ));
            }
            let Ok(text) = std::str::from_utf8(&bytes) else {
                continue;
            };
            let mut start = 0;
            while start < text.len() && passages.len() < MAX_PASSAGES {
                let mut end = (start + WINDOW).min(text.len());
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                if end < text.len()
                    && let Some(split) = text[start..end].rfind(char::is_whitespace)
                    && split >= WINDOW / 2
                {
                    end = start + split;
                }
                let features = model.embed(&text[start..end]);
                if features != 0 {
                    passages.push(Passage {
                        entry: entry_id,
                        offset: start as u64,
                        length: end - start,
                        features,
                    });
                }
                start = end;
            }
        }
        if started.elapsed() >= MAX_TEXT_TIME {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "semantic text indexing exceeded the time budget",
            ));
        }
        let count = passages.len();
        let index = Index {
            version: 1,
            model: model_id(),
            tokenizer: TOKENIZER.into(),
            passages,
        };
        let bytes = serde_json::to_vec(&index).map_err(io::Error::other)?;
        let descriptor = IndexDescriptor::for_bytes(&bytes);
        if !descriptor.valid() {
            return Err(invalid("semantic index exceeds its protection group"));
        }
        let mut staging = tempfile::NamedTempFile::new_in(parent(destination))?;
        if self.split.is_some() {
            self.write_split_copy(staging.as_file_mut(), Some(&bytes))?;
        } else {
            self.write_indexed_copy(staging.as_file_mut(), Some((descriptor, &bytes)))?;
        }
        publish_file(staging, destination)?;
        Ok(count)
    }

    pub(super) fn index_outcome(&mut self) -> io::Result<Option<Outcome>> {
        if let Some(layout) = &self.split {
            return layout.index(&mut self.source, self.end);
        }
        let Some(descriptor) = &self.manifest.index else {
            return Ok(None);
        };
        let digest = blake3::Hash::from_hex(&descriptor.digest).expect("validated index digest");
        let outcome = recover(
            &mut self.source,
            self.end,
            &contiguous(self.index_offset, descriptor.size),
            descriptor.size,
            Some(digest.as_bytes()),
            |_| true,
        )?;
        Ok(Some(outcome))
    }

    pub(super) fn write_indexed_copy(
        &mut self,
        output: &mut impl Write,
        index: Option<(IndexDescriptor, &[u8])>,
    ) -> io::Result<()> {
        let header = if index.is_some() {
            INDEX_HEADER
        } else {
            HEADER
        };
        output.write_all(header)?;
        self.write_data_groups(output)?;
        let offset = u64::from_le_bytes(self.footer[6..14].try_into().unwrap());
        let mut manifest: super::Manifest =
            serde_json::from_slice(&self.canonical).map_err(io::Error::other)?;
        manifest.index = index.as_ref().map(|(descriptor, _)| descriptor.clone());
        manifest.validate(offset, header[5])?;
        let canonical = serde_json::to_vec(&manifest).map_err(io::Error::other)?;
        if canonical.len() > super::MAX_MANIFEST {
            return Err(invalid("indexed manifest too large"));
        }
        for segment in canonical.chunks(MAX_INPUT) {
            output.write_all(&pack(segment)?)?;
        }
        if let Some((_, bytes)) = index {
            output.write_all(&pack(bytes)?)?;
        }
        let mut footer = self.footer.clone();
        footer[..6].copy_from_slice(header);
        footer[14..18].copy_from_slice(&(canonical.len() as u32).to_le_bytes());
        footer[18..].copy_from_slice(blake3::hash(&canonical).as_bytes());
        output.write_all(&pack(&footer)?)
    }

    /// Returns None if the index is missing, unavailable or incompatible.
    pub fn search_semantic(&mut self, query: &str) -> io::Result<Option<Vec<SemanticHit<'_>>>> {
        if !(1..=4096).contains(&query.len()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid semantic query length",
            ));
        }
        let Some(bytes) = self.index_outcome()?.and_then(|outcome| outcome.bytes) else {
            return Ok(None);
        };
        let Ok(index) = serde_json::from_slice::<Index>(&bytes) else {
            return Ok(None);
        };
        if index.version != 1
            || index.model != model_id()
            || index.tokenizer != TOKENIZER
            || index.passages.len() > MAX_PASSAGES
        {
            return Ok(None);
        }
        let features = Model::new().embed(query);
        if features == 0 {
            return Ok(None);
        }
        let mut hits = Vec::new();
        for passage in index.passages {
            let Some(entry) = self.manifest.entries.get(passage.entry) else {
                return Ok(None);
            };
            if passage.length == 0
                || passage.length > WINDOW
                || passage.features == 0
                || !entry.file.as_ref().is_some_and(|file| {
                    passage
                        .offset
                        .checked_add(passage.length as u64)
                        .is_some_and(|end| end <= file.size)
                })
            {
                return Ok(None);
            }
            let shared = (features & passage.features).count_ones();
            if shared > 0 {
                let norm = f64::from(features.count_ones() * passage.features.count_ones()).sqrt();
                hits.push(SemanticHit {
                    path: &entry.path,
                    offset: passage.offset,
                    length: passage.length,
                    score: f64::from(shared) / norm,
                });
            }
        }
        hits.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then(a.path.cmp(b.path))
                .then(a.offset.cmp(&b.offset))
        });
        hits.truncate(100);
        Ok(Some(hits))
    }
}
