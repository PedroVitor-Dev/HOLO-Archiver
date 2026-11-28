use std::collections::HashMap;
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::path::Path;

use fastcdc::v2020::StreamCDC;

use super::codec::{BlockEncoder, Coding, Dictionary, RoutingStats, packed_signature};
use super::manifest::{
    ArchivedFile, Chunk, Entry, MAX_CHUNKS, MAX_ENTRIES, MAX_MANIFEST, MAX_REFS, Manifest,
    check_path,
};
use super::protection::{STRIPE, write_stripe};
use super::{
    CHUNK_AVG, CHUNK_MAX, CHUNK_MIN, FOOTER_SIZE, HEADER, invalid, parent, publish_file,
    require_new,
};
use crate::{MAX_INPUT, pack, protected_len};

#[derive(Debug)]
pub struct PackStats {
    pub original_bytes: u64,
    pub unique_bytes: u64,
    pub stored_bytes: u64,
    pub archive_bytes: u64,
    pub routing: RoutingStats,
}

#[derive(Default)]
pub struct PackOptions<'a> {
    pub dictionary: Option<&'a Dictionary>,
    pub structured: bool,
}

pub fn pack_path(input: &Path, destination: &Path) -> io::Result<PackStats> {
    pack_path_with_dictionary(input, destination, None)
}

pub fn pack_path_with_dictionary(
    input: &Path,
    destination: &Path,
    dictionary: Option<&Dictionary>,
) -> io::Result<PackStats> {
    pack_path_with_options(
        input,
        destination,
        PackOptions {
            dictionary,
            ..PackOptions::default()
        },
    )
}

pub fn pack_path_with_options(
    input: &Path,
    destination: &Path,
    options: PackOptions<'_>,
) -> io::Result<PackStats> {
    pack_in_format(input, destination, options, 3, HEADER)
}

#[cfg(test)]
pub(super) fn pack_at_level(
    input: &Path,
    destination: &Path,
    dictionary: Option<&Dictionary>,
    zstd_level: i32,
) -> io::Result<PackStats> {
    pack_in_format(
        input,
        destination,
        PackOptions {
            dictionary,
            ..PackOptions::default()
        },
        zstd_level,
        super::CODEC_HEADER,
    )
}

#[cfg(test)]
pub(super) fn pack_v04(input: &Path, destination: &Path) -> io::Result<PackStats> {
    pack_at_level(input, destination, None, 3)
}

fn pack_in_format(
    input: &Path,
    destination: &Path,
    options: PackOptions<'_>,
    zstd_level: i32,
    header: &[u8; 6],
) -> io::Result<PackStats> {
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
    let dictionary = options.dictionary;
    let mut encoder = BlockEncoder::new(dictionary, zstd_level)?;
    encoder.structured = options.structured;
    let mut writer = Writer {
        output: staging.as_file_mut(),
        encoder,
        dictionary,
        manifest: Manifest {
            folder: meta.is_dir(),
            chunks: Vec::new(),
            entries: Vec::new(),
            dictionary: None,
            protection_groups: (header == HEADER).then(Vec::new),
            index: None,
        },
        ids: HashMap::new(),
        stripe: Vec::new(),
        group: Vec::new(),
        logical_offset: header.len() as u64,
        discovered: 0,
        refs: 0,
        stats: PackStats {
            original_bytes: 0,
            unique_bytes: 0,
            stored_bytes: 0,
            archive_bytes: 0,
            routing: RoutingStats::default(),
        },
    };
    writer.output.write_all(header)?;
    writer.stats.archive_bytes = HEADER.len() as u64;

    if meta.is_dir() {
        writer.walk(&input, "", &meta)?;
    } else {
        let name = input
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| invalid("source filename must be valid UTF-8"))?;
        check_path(name)?;
        let file = writer.read_file(&input, &meta, name)?;
        writer.manifest.entries.push(Entry {
            path: name.to_owned(),
            file: Some(file),
        });
    }
    let stats = writer.finish(header)?;
    publish_file(staging, destination)?;
    Ok(stats)
}

struct Writer<'a> {
    output: &'a mut File,
    encoder: BlockEncoder<'a>,
    dictionary: Option<&'a Dictionary>,
    manifest: Manifest,
    ids: HashMap<blake3::Hash, usize>,
    stripe: Vec<Vec<u8>>,
    group: Vec<u8>,
    logical_offset: u64,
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
                let file = self.read_file(&path, &meta, &relative)?;
                self.manifest.entries.push(Entry {
                    path: relative,
                    file: Some(file),
                });
            }
        }
        unchanged(before, &checked_metadata(dir)?)
    }

    fn read_file(
        &mut self,
        path: &Path,
        before: &Metadata,
        relative: &str,
    ) -> io::Result<ArchivedFile> {
        let file = File::open(path)?;
        unchanged(before, &file.metadata()?)?;
        let mut hash = blake3::Hasher::new();
        let mut size = 0;
        let mut chunks = Vec::new();
        let mut packed = false;
        let source = (&file).take(before.len().saturating_add(1));
        for item in StreamCDC::new(source, CHUNK_MIN, CHUNK_AVG, CHUNK_MAX) {
            let data = item.map_err(io::Error::other)?.data;
            self.refs += 1;
            size += data.len() as u64;
            if self.refs > MAX_REFS || size > before.len() {
                return Err(invalid("too many chunk references or source file grew"));
            }
            if size == data.len() as u64 {
                packed = packed_signature(&data);
            }
            hash.update(&data);
            chunks.push(self.store_chunk(relative, &data, packed)?);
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

    fn store_chunk(&mut self, path: &str, data: &[u8], packed: bool) -> io::Result<usize> {
        let hash = blake3::hash(data);
        if let Some(&id) = self.ids.get(&hash) {
            return Ok(id);
        }
        let id = self.manifest.chunks.len();
        if id == MAX_CHUNKS {
            return Err(invalid("too many unique chunks"));
        }
        let (codec, payload) = self.encoder.encode(path, data, packed)?;
        if codec == Coding::ZstdDictionary && self.manifest.dictionary.is_none() {
            self.manifest.dictionary = self
                .dictionary
                .map(|dict| dict.digest().to_hex().to_string());
        }
        let payload = payload.as_ref();
        let offset = self.logical_offset;
        self.logical_offset += protected_len(payload.len()) as u64;
        if self.manifest.protection_groups.is_some() {
            if self.group.len() + payload.len() > MAX_INPUT {
                self.flush_group()?;
            }
            self.group.extend_from_slice(payload);
        } else {
            let frame = pack(payload)?;
            self.stats.archive_bytes += frame.len() as u64;
            self.stripe.push(frame);
            if self.stripe.len() == STRIPE {
                self.flush_stripe()?;
            }
        }
        self.manifest.chunks.push(Chunk {
            offset,
            stored: payload.len(),
            size: data.len(),
            codec: codec.tag(),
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

    fn flush_group(&mut self) -> io::Result<()> {
        if !self.group.is_empty() {
            let groups = self
                .manifest
                .protection_groups
                .as_mut()
                .expect("shared writer");
            groups.push(blake3::hash(&self.group).to_hex().to_string());
            let frame = pack(&self.group)?;
            self.output.write_all(&frame)?;
            self.stats.archive_bytes += frame.len() as u64;
            self.group.clear();
        }
        Ok(())
    }

    fn append_frame(&mut self, data: &[u8]) -> io::Result<u64> {
        let offset = self.stats.archive_bytes;
        let frame = pack(data)?;
        self.output.write_all(&frame)?;
        self.stats.archive_bytes += frame.len() as u64;
        Ok(offset)
    }

    fn finish(mut self, header: &[u8; 6]) -> io::Result<PackStats> {
        self.flush_stripe()?;
        self.flush_group()?;
        let manifest_offset = self.stats.archive_bytes;
        self.manifest.validate(manifest_offset, header[5])?;
        let manifest = serde_json::to_vec(&self.manifest).map_err(io::Error::other)?;
        if manifest.len() > MAX_MANIFEST {
            return Err(invalid("archive manifest exceeds 16 MiB"));
        }
        for segment in manifest.chunks(MAX_INPUT) {
            self.append_frame(segment)?;
        }
        let mut footer = [0; FOOTER_SIZE];
        footer[..6].copy_from_slice(header);
        footer[6..14].copy_from_slice(&manifest_offset.to_le_bytes());
        footer[14..18].copy_from_slice(&(manifest.len() as u32).to_le_bytes());
        footer[18..].copy_from_slice(blake3::hash(&manifest).as_bytes());
        self.append_frame(&footer)?;
        self.stats.routing = self.encoder.stats;
        Ok(self.stats)
    }
}

fn checked_metadata(path: &Path) -> io::Result<Metadata> {
    let metadata = fs::symlink_metadata(path)?;
    let link = metadata.file_type().is_symlink();
    #[cfg(windows)]
    let link = {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        link || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    };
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
