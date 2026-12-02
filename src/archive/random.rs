//! Random access to the files of an archive, for a mounted volume.
//!
//! Range reads for previews start a fresh reader and walk a file from its first chunk. A mounted
//! volume instead reads any offset of large files many times, so this reader finds the chunk by
//! binary search and keeps the group window, the delta bases and recently decoded chunks between
//! calls. Every chunk is still checked against its manifest digest before any byte is returned.

use std::collections::{HashMap, VecDeque};
use std::io::{self, ErrorKind, Read, Seek};
use std::mem;
use std::sync::Arc;

use super::{Archive, Bases, ChunkReader, EntryInfo, delta, shared, split};

/// Reader caches that survive between calls.
#[derive(Default)]
struct State {
    reads: shared::Reads,
    split_reads: split::Reads,
    delta: Option<delta::DeltaDecoder>,
    bases: Bases,
    highest: Option<usize>,
}

/// Recently decoded chunks within a memory budget, least recently used first out.
#[derive(Default)]
struct Decoded {
    contents: HashMap<usize, Arc<[u8]>>,
    order: VecDeque<usize>,
    kept: usize,
}

impl Decoded {
    const BUDGET: usize = 64 << 20;

    fn get(&mut self, id: usize) -> Option<Arc<[u8]>> {
        let data = self.contents.get(&id)?.clone();
        if let Some(position) = self.order.iter().rposition(|&kept| kept == id) {
            self.order.remove(position);
            self.order.push_back(id);
        }
        Some(data)
    }

    fn keep(&mut self, id: usize, data: Arc<[u8]>) {
        self.kept += data.len();
        if let Some(old) = self.contents.insert(id, data) {
            self.kept -= old.len();
        } else {
            self.order.push_back(id);
        }
        while self.kept > Self::BUDGET && self.order.len() > 1 {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if let Some(content) = self.contents.remove(&old) {
                self.kept -= content.len();
            }
        }
    }
}

pub struct RandomReader<R> {
    archive: Archive<R>,
    state: State,
    /// Logical start of every chunk of each entry; empty for directories.
    starts: Vec<Vec<u64>>,
    decoded: Decoded,
}

impl<R: Read + Seek> RandomReader<R> {
    pub fn new(archive: Archive<R>) -> Self {
        let chunks = &archive.manifest.chunks;
        let starts = archive
            .manifest
            .entries
            .iter()
            .map(|entry| {
                let Some(file) = &entry.file else {
                    return Vec::new();
                };
                let mut next = 0;
                file.chunks
                    .iter()
                    .map(|&id| {
                        let start = next;
                        next += chunks[id].size as u64;
                        start
                    })
                    .collect()
            })
            .collect();
        Self {
            archive,
            state: State::default(),
            starts,
            decoded: Decoded::default(),
        }
    }

    /// Entries in manifest order; the position of an entry is its index for `read`.
    pub fn entries(&self) -> impl Iterator<Item = EntryInfo<'_>> {
        self.archive.entries()
    }

    pub fn is_folder(&self) -> bool {
        self.archive.is_folder()
    }

    /// Read the bytes of entry `index` at `offset` into `output`, returning how many were read.
    ///
    /// Fewer bytes than requested come back only at the end of the file. A chunk that cannot be
    /// read or recovered fails the call; damaged bytes are never returned.
    pub fn read(&mut self, index: usize, offset: u64, output: &mut [u8]) -> io::Result<usize> {
        let size = self
            .archive
            .manifest
            .entries
            .get(index)
            .and_then(|entry| entry.file.as_ref())
            .map(|file| file.size)
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "no file with that index"))?;
        if output.is_empty() || offset >= size {
            return Ok(0);
        }
        let starts = &self.starts[index];
        let chunks = starts.len();
        let mut position = starts.partition_point(|&start| start <= offset) - 1;
        let mut skip = (offset - starts[position]) as usize;
        let mut written = 0;
        while written < output.len() && position < chunks {
            let id = self.archive.manifest.entries[index]
                .file
                .as_ref()
                .expect("checked above")
                .chunks[position];
            let data = self.chunk(id)?;
            let tail = &data[skip..];
            let count = tail.len().min(output.len() - written);
            output[written..written + count].copy_from_slice(&tail[..count]);
            written += count;
            position += 1;
            skip = 0;
        }
        Ok(written)
    }

    fn chunk(&mut self, id: usize) -> io::Result<Arc<[u8]>> {
        if let Some(data) = self.decoded.get(id) {
            return Ok(data);
        }
        let archive = &mut self.archive;
        let state = &mut self.state;
        let mut reader = ChunkReader {
            source: &mut archive.source,
            end: archive.end,
            interleaved: archive.interleaved,
            shared: archive.shared.as_ref(),
            reads: mem::take(&mut state.reads),
            split: archive.split.as_ref(),
            split_reads: mem::take(&mut state.split_reads),
            delta: state.delta.take(),
            bases: mem::take(&mut state.bases),
            // A group read once serves the neighbouring chunks of sequential reads.
            read_ahead: true,
            highest: state.highest,
            chunks: &archive.manifest.chunks,
            decoder: &mut archive.decoder,
        };
        let result = reader.decoded_chunk(id);
        state.reads = reader.reads;
        state.split_reads = reader.split_reads;
        state.delta = reader.delta;
        state.bases = reader.bases;
        state.highest = reader.highest;
        let data: Arc<[u8]> = result?.into();
        self.decoded.keep(id, data.clone());
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Cursor;

    use super::*;
    use crate::archive::{Container, PackOptions, Protection, pack_path_with_options};

    fn pack(container: Container) -> io::Result<(Vec<u8>, Vec<u8>)> {
        let dir = tempfile::tempdir()?;
        let source = dir.path().join("source");
        fs::create_dir(&source)?;
        // Varied, partly repeated bytes produce many chunks, deduplication and deltas.
        let mut big = Vec::new();
        let mut state = 7u32;
        for block in 0..96 {
            for _ in 0..4096 {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                big.push(if block % 3 == 0 {
                    (state >> 24) as u8
                } else {
                    (block * 7) as u8
                });
            }
        }
        fs::write(source.join("big.bin"), &big)?;
        fs::write(source.join("small.txt"), b"HOLO random access")?;
        let output = dir.path().join("out.holo");
        let options = PackOptions {
            container,
            ..PackOptions::default()
        };
        pack_path_with_options(&source, &output, options)?;
        Ok((fs::read(output)?, big))
    }

    fn check(bytes: Vec<u8>, big: &[u8]) -> io::Result<()> {
        let mut reader = RandomReader::new(Archive::open(Cursor::new(bytes))?);
        let index = reader
            .entries()
            .position(|entry| entry.path == "big.bin")
            .unwrap();
        let mut buffer = vec![0; 70_000];
        let mut state = 99u64;
        for _ in 0..200 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let offset = (state >> 33) % (big.len() as u64 + 10);
            let length = ((state >> 13) % buffer.len() as u64) as usize + 1;
            let count = reader.read(index, offset, &mut buffer[..length])?;
            let start = (offset as usize).min(big.len());
            let expected = &big[start..(start + length).min(big.len())];
            assert_eq!(
                &buffer[..count],
                expected,
                "offset {offset} length {length}"
            );
        }
        let mut whole = Vec::new();
        let mut offset = 0;
        loop {
            let count = reader.read(index, offset, &mut buffer)?;
            if count == 0 {
                break;
            }
            whole.extend_from_slice(&buffer[..count]);
            offset += count as u64;
        }
        assert_eq!(whole, big);
        Ok(())
    }

    #[test]
    fn random_reads_match_the_source_in_every_container() -> io::Result<()> {
        for container in [Container::V07(Protection::Normal), Container::V05] {
            let (bytes, big) = pack(container)?;
            check(bytes, &big)?;
        }
        Ok(())
    }

    #[test]
    fn damage_beyond_repair_fails_the_read_without_wrong_bytes() -> io::Result<()> {
        let (bytes, big) = pack(Container::V07(Protection::None))?;
        let middle = bytes.len() / 2;
        for start in [middle, 200, bytes.len() - 300] {
            let mut damaged = bytes.clone();
            for byte in &mut damaged[start..start + 64] {
                *byte ^= 0xFF;
            }
            // Metadata damage may already fail the open; that is a refusal too.
            let Ok(archive) = Archive::open(Cursor::new(damaged)) else {
                continue;
            };
            let mut reader = RandomReader::new(archive);
            let index = reader
                .entries()
                .position(|entry| entry.path == "big.bin")
                .unwrap();
            let mut buffer = vec![0; 65_536];
            let mut offset = 0;
            while offset < big.len() as u64 {
                match reader.read(index, offset, &mut buffer) {
                    Ok(0) => break,
                    Ok(count) => {
                        let start = offset as usize;
                        assert_eq!(&buffer[..count], &big[start..start + count]);
                        offset += count as u64;
                    }
                    Err(_) => offset += buffer.len() as u64,
                }
            }
        }
        Ok(())
    }

    #[test]
    fn damaged_chunks_are_recovered_or_refused() -> io::Result<()> {
        let (mut bytes, big) = pack(Container::V07(Protection::Normal))?;
        // Past the 32-byte header, inside the source region.
        bytes[4_000] ^= 0x55;
        let state = Archive::open(Cursor::new(bytes.clone()))?.verify()?.state();
        assert_eq!(state, crate::archive::GroupState::Recovered);
        check(bytes, &big)
    }
}
