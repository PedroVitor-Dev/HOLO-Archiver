use std::collections::{HashMap, HashSet};
use std::io;

use caseless::Caseless;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use super::codec::{Codec, Coding, check_digest};
use super::semantic::IndexDescriptor;
use super::{CHUNK_MAX, HEADER, invalid, protected_len};

pub(super) const MAX_ENTRIES: usize = 50_000;
pub(super) const MAX_CHUNKS: usize = 50_000;
pub(super) const MAX_REFS: usize = 500_000;
pub(super) const MAX_MANIFEST: usize = 16 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manifest {
    pub folder: bool,
    pub chunks: Vec<Chunk>,
    pub entries: Vec<Entry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dictionary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protection_groups: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<IndexDescriptor>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Chunk {
    pub offset: u64,
    pub stored: usize,
    pub size: usize,
    pub codec: Codec,
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_hash: Option<String>,
    /// Earlier chunk this one is a delta against; format 0.7 only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<usize>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    pub path: String,
    pub file: Option<ArchivedFile>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ArchivedFile {
    pub size: u64,
    pub hash: String,
    pub chunks: Vec<usize>,
}

pub(super) fn check_path(path: &str) -> io::Result<String> {
    let mut count = 0;
    if path.len() > 1024 {
        return Err(invalid("archive path exceeds 1024 UTF-8 bytes"));
    }
    for name in path.split('/') {
        count += 1;
        let stem = name.split('.').next().unwrap().trim_end_matches(' ');
        let device = stem.to_ascii_uppercase();
        let numbered_device = device
            .strip_prefix("COM")
            .or_else(|| device.strip_prefix("LPT"))
            .is_some_and(|suffix| {
                matches!(
                    suffix,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            });
        if name.is_empty()
            || name == "."
            || name == ".."
            || name.len() > 255
            || name.ends_with(['.', ' '])
            || name
                .chars()
                .any(|c| c.is_control() || "<>:\\|\"?*".contains(c))
            || matches!(
                device.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            )
            || numbered_device
        {
            return Err(invalid(format!("non-portable archive path: {path:?}")));
        }
    }
    if count > 64 {
        return Err(invalid("archive path exceeds 64 components"));
    }
    Ok(path.nfd().default_case_fold().nfc().collect())
}

impl Manifest {
    pub fn validate(&self, manifest_offset: u64, version: u8) -> io::Result<()> {
        if self.entries.len() > MAX_ENTRIES || self.chunks.len() > MAX_CHUNKS {
            return Err(invalid("too many archive entries or chunks"));
        }
        if !self.folder
            && !matches!(self.entries.as_slice(), [entry] if entry.file.is_some() && !entry.path.contains('/'))
        {
            return Err(invalid("invalid single-file archive"));
        }

        if self
            .dictionary
            .as_ref()
            .is_some_and(|digest| version < 4 || !check_digest(digest))
        {
            return Err(invalid("invalid dictionary digest in manifest"));
        }
        if self.index.is_some() != (version == 6)
            || self.index.as_ref().is_some_and(|index| !index.valid())
        {
            return Err(invalid("invalid semantic index descriptor"));
        }
        let mut uses_dictionary = false;
        let mut offset = HEADER.len() as u64;
        let mut chunk_hashes = HashSet::new();
        for chunk in &self.chunks {
            if chunk.base.is_some() {
                return Err(invalid("delta chunks require format 0.7"));
            }
            let coding = chunk.codec.coding()?;
            if matches!(coding, Coding::Columnar | Coding::ColumnarDrift) && version < 5 {
                return Err(invalid("columnar codec requires format 0.5"));
            }
            uses_dictionary |= coding == Coding::ZstdDictionary;
            if matches!(chunk.codec, Codec::Id(_)) != (version >= 4) {
                return Err(invalid(
                    "codec ID encoding does not match the archive version",
                ));
            }
            let hash = blake3::Hash::from_hex(&chunk.hash).map_err(io::Error::other)?;
            if chunk.offset != offset
                || chunk.size == 0
                || chunk.size > CHUNK_MAX
                || chunk.stored == 0
                || match coding {
                    Coding::Raw => chunk.stored != chunk.size,
                    _ => chunk.stored >= chunk.size,
                }
                || hash.to_hex().as_str() != chunk.hash
                || !chunk_hashes.insert(hash)
                || match &chunk.payload_hash {
                    Some(encoded) => {
                        version < 3
                            || !blake3::Hash::from_hex(encoded)
                                .is_ok_and(|digest| digest.to_hex().as_str() == encoded)
                    }
                    None => version >= 3,
                }
            {
                return Err(invalid("invalid chunk table"));
            }
            offset += protected_len(chunk.stored) as u64;
        }
        if uses_dictionary != self.dictionary.is_some() {
            return Err(invalid(
                "archive dictionary reference does not match its codecs",
            ));
        }
        if self.protection_groups.is_some() != (version >= 5) {
            return Err(invalid(
                "protection group table does not match the archive version",
            ));
        }
        if version < 5 && offset != manifest_offset {
            return Err(invalid("manifest offset does not match the chunk table"));
        }

        let mut paths = HashSet::new();
        let mut seen = HashMap::new();
        let mut previous = None;
        let mut refs = 0;
        let mut next_chunk = 0;
        for entry in &self.entries {
            if !paths.insert(check_path(&entry.path)?)
                || previous
                    .is_some_and(|prev: &str| !prev.split('/').cmp(entry.path.split('/')).is_lt())
            {
                return Err(invalid("colliding or unordered archive paths"));
            }
            previous = Some(entry.path.as_str());
            if let Some((parent, _)) = entry.path.rsplit_once('/')
                && seen.get(parent) != Some(&true)
            {
                return Err(invalid(
                    "missing parent directory or file/directory conflict",
                ));
            }
            seen.insert(entry.path.as_str(), entry.file.is_none());

            if let Some(file) = &entry.file {
                refs += file.chunks.len();
                let hash = blake3::Hash::from_hex(&file.hash).map_err(io::Error::other)?;
                if refs > MAX_REFS || hash.to_hex().as_str() != file.hash {
                    return Err(invalid("invalid file manifest"));
                }
                let mut size = 0;
                for &id in &file.chunks {
                    let chunk = self
                        .chunks
                        .get(id)
                        .ok_or_else(|| invalid("unknown chunk reference"))?;
                    if id > next_chunk {
                        return Err(invalid("chunks are out of first-use order"));
                    }
                    if id == next_chunk {
                        next_chunk += 1;
                    }
                    size += chunk.size as u64;
                }
                if size != file.size {
                    return Err(invalid("file size does not match its chunks"));
                }
            }
        }
        if next_chunk != self.chunks.len() {
            return Err(invalid("unreferenced chunks"));
        }
        Ok(())
    }
}
