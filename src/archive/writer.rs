use std::collections::HashMap;
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::path::Path;

use fastcdc::v2020::StreamCDC;

use super::manifest::{
    ArchivedFile, Chunk, Codec, Entry, MAX_CHUNKS, MAX_ENTRIES, MAX_MANIFEST, MAX_REFS, Manifest,
    check_path,
};
use super::protection::{STRIPE, write_stripe};
use super::{
    CHUNK_AVG, CHUNK_MAX, CHUNK_MIN, FOOTER_SIZE, HEADER, invalid, parent, publish_file,
    require_new,
};
use crate::{MAX_INPUT, pack};

#[derive(Debug)]
pub struct PackStats {
    pub original_bytes: u64,
    pub unique_bytes: u64,
    pub stored_bytes: u64,
    pub archive_bytes: u64,
}

pub fn pack_path(input: &Path, destination: &Path) -> io::Result<PackStats> {
    let input: std::path::PathBuf = input.components().collect();
    let meta = checked_metadata(&input)?;
    let input = input.canonicalize()?;
    let output_parent = parent(destination).canonicalize()?;
    if meta.is_dir() && output_parent.starts_with(&input) {
        return Err(invalid(
            "archive output must be outside the source directory",
        ));
    }
    require_new(destination)?;

    let mut staging = tempfile::NamedTempFile::new_in(output_parent)?;
    let mut writer = Writer {
        output: staging.as_file_mut(),
        compressor: zstd::bulk::Compressor::new(3)?,
        manifest: Manifest {
            folder: meta.is_dir(),
            chunks: Vec::new(),
            entries: Vec::new(),
        },
        ids: HashMap::new(),
        stripe: Vec::new(),
        discovered: 0,
        refs: 0,
        stats: PackStats {
            original_bytes: 0,
            unique_bytes: 0,
            stored_bytes: 0,
            archive_bytes: 0,
        },
    };
    writer.output.write_all(HEADER)?;
    writer.stats.archive_bytes = HEADER.len() as u64;

    if meta.is_dir() {
        writer.walk(&input, "", &meta)?;
    } else {
        let name = input
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| invalid("source filename must be valid UTF-8"))?;
        check_path(name)?;
        let file = writer.read_file(&input, &meta)?;
        writer.manifest.entries.push(Entry {
            path: name.to_owned(),
            file: Some(file),
        });
    }
    let stats = writer.finish()?;
    publish_file(staging, destination)?;
    Ok(stats)
}

struct Writer<'a> {
    output: &'a mut File,
    compressor: zstd::bulk::Compressor<'static>,
    manifest: Manifest,
    ids: HashMap<blake3::Hash, usize>,
    stripe: Vec<Vec<u8>>,
    discovered: usize,
    refs: usize,
    stats: PackStats,
}

impl Writer<'_> {
    fn walk(&mut self, dir: &Path, prefix: &str, before: &Metadata) -> io::Result<()> {
        let mut children = Vec::new();
        for child in fs::read_dir(dir)? {
            self.discovered += 1;
            if self.discovered > MAX_ENTRIES {
                return Err(invalid("too many archive entries"));
            }
            let name = child?
                .file_name()
                .into_string()
                .map_err(|_| invalid("source filename must be valid UTF-8"))?;
            children.push(name);
        }
        children.sort_unstable();
        for name in children {
            let path = dir.join(&name);
            let relative = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            check_path(&relative)?;
            let meta = checked_metadata(&path)?;
            if meta.is_dir() {
                self.manifest.entries.push(Entry {
                    path: relative.clone(),
                    file: None,
                });
                self.walk(&path, &relative, &meta)?;
            } else {
                let file = self.read_file(&path, &meta)?;
                self.manifest.entries.push(Entry {
                    path: relative,
                    file: Some(file),
                });
            }
        }
        unchanged(before, &checked_metadata(dir)?)
    }

    fn read_file(&mut self, path: &Path, before: &Metadata) -> io::Result<ArchivedFile> {
        let file = File::open(path)?;
        unchanged(before, &file.metadata()?)?;
        let mut hash = blake3::Hasher::new();
        let mut size = 0;
        let mut chunks = Vec::new();
        let source = (&file).take(before.len().saturating_add(1));
        for item in StreamCDC::new(source, CHUNK_MIN, CHUNK_AVG, CHUNK_MAX) {
            let data = item.map_err(io::Error::other)?.data;
            self.refs += 1;
            size += data.len() as u64;
            if self.refs > MAX_REFS || size > before.len() {
                return Err(invalid("too many chunk references or source file grew"));
            }
            hash.update(&data);
            chunks.push(self.store_chunk(&data)?);
        }
        unchanged(before, &file.metadata()?)?;
        unchanged(before, &checked_metadata(path)?)?;
        if size != before.len() {
            return Err(invalid("source file size changed during pack"));
        }
        self.stats.original_bytes += size;
        Ok(ArchivedFile {
            size,
            hash: hash.finalize().to_hex().to_string(),
            chunks,
        })
    }

    fn store_chunk(&mut self, data: &[u8]) -> io::Result<usize> {
        let hash = blake3::hash(data);
        if let Some(&id) = self.ids.get(&hash) {
            return Ok(id);
        }
        let id = self.manifest.chunks.len();
        if id == MAX_CHUNKS {
            return Err(invalid("too many unique chunks"));
        }
        let compressed = self.compressor.compress(data)?;
        let (codec, payload) = if compressed.len() < data.len() {
            (Codec::Zstd, compressed.as_slice())
        } else {
            (Codec::Raw, data)
        };
        let offset = self.stats.archive_bytes;
        let frame = pack(payload)?;
        self.stats.archive_bytes += frame.len() as u64;
        self.stripe.push(frame);
        if self.stripe.len() == STRIPE {
            self.flush_stripe()?;
        }
        self.manifest.chunks.push(Chunk {
            offset,
            stored: payload.len(),
            size: data.len(),
            codec,
            hash: hash.to_hex().to_string(),
            payload_hash: Some(blake3::hash(payload).to_hex().to_string()),
        });
        self.ids.insert(hash, id);
        self.stats.unique_bytes += data.len() as u64;
        self.stats.stored_bytes += payload.len() as u64;
        Ok(id)
    }

    fn flush_stripe(&mut self) -> io::Result<()> {
        write_stripe(&mut self.output, &self.stripe)?;
        self.stripe.clear();
        Ok(())
    }

    fn append_frame(&mut self, data: &[u8]) -> io::Result<u64> {
        let offset = self.stats.archive_bytes;
        let frame = pack(data)?;
        self.output.write_all(&frame)?;
        self.stats.archive_bytes += frame.len() as u64;
        Ok(offset)
    }

    fn finish(mut self) -> io::Result<PackStats> {
        self.flush_stripe()?;
        let manifest_offset = self.stats.archive_bytes;
        self.manifest.validate(manifest_offset, true)?;
        let manifest = serde_json::to_vec(&self.manifest).map_err(io::Error::other)?;
        if manifest.len() > MAX_MANIFEST {
            return Err(invalid("archive manifest exceeds 16 MiB"));
        }
        for segment in manifest.chunks(MAX_INPUT) {
            self.append_frame(segment)?;
        }
        let mut footer = [0; FOOTER_SIZE];
        footer[..6].copy_from_slice(HEADER);
        footer[6..14].copy_from_slice(&manifest_offset.to_le_bytes());
        footer[14..18].copy_from_slice(&(manifest.len() as u32).to_le_bytes());
        footer[18..].copy_from_slice(blake3::hash(&manifest).as_bytes());
        self.append_frame(&footer)?;
        Ok(self.stats)
    }
}

fn checked_metadata(path: &Path) -> io::Result<Metadata> {
    let metadata = fs::symlink_metadata(path)?;
    let mut link = metadata.file_type().is_symlink();
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        link |= metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    }
    if link || !(metadata.is_file() || metadata.is_dir()) {
        return Err(invalid(format!(
            "unsupported source entry: {}",
            path.display()
        )));
    }
    Ok(metadata)
}

fn unchanged(before: &Metadata, after: &Metadata) -> io::Result<()> {
    if before.is_file() != after.is_file()
        || before.is_dir() != after.is_dir()
        || before.len() != after.len()
        || before.modified()? != after.modified()?
    {
        return Err(invalid("source changed during pack"));
    }
    Ok(())
}
