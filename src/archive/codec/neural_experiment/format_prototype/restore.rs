//! Decode chunks through their delta bases and restore files, for any bench container.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use super::delta::DeltaDecoder;
use super::plan::{DELTA, Entry, File};
use crate::archive::codec::{BlockDecoder, Codec};
use crate::archive::{invalid, output, publish_directory, stage_directory};

#[derive(Clone)]
pub(super) struct ChunkInfo {
    pub hash: blake3::Hash,
    pub size: usize,
    pub codec: u16,
    pub base: Option<usize>,
}

pub(super) trait Payloads {
    /// The stored payload of chunk `id`. The first read may be unverified. With `recover`, the
    /// container rebuilds it after the first read failed to decode to the expected content.
    fn payload(&mut self, id: usize, recover: bool) -> io::Result<Option<Vec<u8>>>;
}

pub(super) struct Contents<P> {
    pub payloads: P,
    info: Vec<ChunkInfo>,
    blocks: BlockDecoder,
    delta: DeltaDecoder,
    is_base: Vec<bool>,
    bases: HashMap<usize, Vec<u8>>,
    /// Chunks decoded, including bases decoded for other chunks.
    pub decoded: usize,
}

impl<P: Payloads> Contents<P> {
    pub fn new(payloads: P, info: Vec<ChunkInfo>) -> io::Result<Self> {
        let mut is_base = vec![false; info.len()];
        for base in info.iter().filter_map(|chunk| chunk.base) {
            is_base[base] = true;
        }
        Ok(Self {
            payloads,
            info,
            blocks: BlockDecoder::new(None, None)?,
            delta: DeltaDecoder::new()?,
            is_base,
            bases: HashMap::new(),
            decoded: 0,
        })
    }

    /// Verified content of chunk `id`, or `None` when it or one of its bases is lost.
    pub fn content(&mut self, id: usize) -> io::Result<Option<Vec<u8>>> {
        if let Some(data) = self.bases.get(&id) {
            return Ok(Some(data.clone()));
        }
        let chunk = self.info[id].clone();
        let base = match chunk.base {
            Some(base) => match self.content(base)? {
                Some(data) => Some(data),
                None => return Ok(None),
            },
            None => None,
        };
        for recover in [false, true] {
            let Some(payload) = self.payloads.payload(id, recover)? else {
                continue;
            };
            self.decoded += 1;
            let decoded = match (chunk.codec, &base) {
                (DELTA, Some(base)) => self.delta.decode(base, &payload, chunk.size),
                (DELTA, None) => Err(invalid("delta chunk without a base")),
                (codec, _) => Codec::Id(codec)
                    .coding()
                    .and_then(|coding| self.blocks.decode(coding, payload, chunk.size)),
            };
            if let Ok(data) = decoded
                && data.len() == chunk.size
                && blake3::hash(&data) == chunk.hash
            {
                if self.is_base[id] {
                    self.bases.insert(id, data.clone());
                }
                return Ok(Some(data));
            }
        }
        Ok(None)
    }

    /// Write a file's content, returning whether every chunk and the file digest verified.
    pub fn file(&mut self, file: &File, mut output: impl Write) -> io::Result<bool> {
        let mut hasher = blake3::Hasher::new();
        for &id in &file.chunks {
            let Some(data) = self.content(id)? else {
                return Ok(false);
            };
            hasher.update(&data);
            output.write_all(&data)?;
        }
        Ok(hasher.finalize() == file.hash)
    }

    /// Restore every entry under a new directory, as `unpack-dir` does: verified files go to
    /// output threads and the directory is published once all of them are on stable storage.
    pub fn restore(&mut self, entries: &[Entry], destination: &Path) -> io::Result<()> {
        let staging = stage_directory(destination)?;
        output::with_outputs(|outputs| {
            for entry in entries {
                let path = staging.path().join(&entry.path);
                let Some(file) = &entry.file else {
                    fs::create_dir(&path)?;
                    continue;
                };
                let complete = if file.size <= output::IN_MEMORY {
                    let mut bytes = Vec::with_capacity(file.size as usize);
                    let complete = self.file(file, &mut bytes)?;
                    if complete {
                        outputs.write(path, bytes)?;
                    }
                    complete
                } else {
                    let mut output = fs::File::create_new(&path)?;
                    let complete = self.file(file, &mut output)?;
                    outputs.sync(output)?;
                    complete
                };
                if !complete {
                    return Err(invalid(format!("{}: content is missing", entry.path)));
                }
            }
            Ok(())
        })?;
        publish_directory(staging, destination)
    }

    /// Files whose content and digest verify, without writing them.
    pub fn restorable(&mut self, entries: &[Entry]) -> io::Result<usize> {
        let mut restored = 0;
        for file in entries.iter().filter_map(|entry| entry.file.as_ref()) {
            restored += usize::from(self.file(file, io::sink())?);
        }
        Ok(restored)
    }
}
