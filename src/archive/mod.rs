mod manifest;
mod writer;

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;

use manifest::{ArchivedFile, Codec, MAX_MANIFEST, Manifest};

use crate::{MAX_INPUT, protected_len, unpack};

pub use writer::{PackStats, pack_path};

pub const HEADER: &[u8] = b"HOLO\x00\x02";
const CHUNK_MIN: usize = 4 * 1024;
const CHUNK_AVG: usize = 16 * 1024;
const CHUNK_MAX: usize = 64 * 1024;
const FOOTER_SIZE: usize = 6 + 8 + 4 + 32;

pub struct Archive<R> {
    source: R,
    manifest: Manifest,
}

pub struct EntryInfo<'a> {
    pub path: &'a str,
    pub size: Option<u64>,
}

impl<R: Read + Seek> Archive<R> {
    pub fn open(mut source: R) -> io::Result<Self> {
        let end = source.seek(SeekFrom::End(0))?;
        let footer_offset = end
            .checked_sub(protected_len(FOOTER_SIZE) as u64)
            .ok_or_else(|| invalid("archive is missing its format 0.2 footer"))?;
        let footer = recover_frame(&mut source, footer_offset, FOOTER_SIZE)?;
        if &footer[..6] != HEADER {
            return Err(invalid("invalid format 0.2 footer signature"));
        }
        let manifest_offset = u64::from_le_bytes(footer[6..14].try_into().unwrap());
        let manifest_size = u32::from_le_bytes(footer[14..18].try_into().unwrap()) as usize;
        if !(1..=MAX_MANIFEST).contains(&manifest_size) || manifest_offset < HEADER.len() as u64 {
            return Err(invalid("invalid manifest bounds"));
        }
        let segments = manifest_size.div_ceil(MAX_INPUT);
        let tail = manifest_size - (segments - 1) * MAX_INPUT;
        let manifest_span = (segments - 1) * protected_len(MAX_INPUT) + protected_len(tail);
        if manifest_offset.checked_add(manifest_span as u64) != Some(footer_offset) {
            return Err(invalid("invalid manifest extent"));
        }

        let mut canonical = Vec::with_capacity(manifest_size);
        let mut offset = manifest_offset;
        while canonical.len() < manifest_size {
            let size = (manifest_size - canonical.len()).min(MAX_INPUT);
            canonical.extend(recover_frame(&mut source, offset, size)?);
            offset += protected_len(size) as u64;
        }
        if blake3::hash(&canonical).as_bytes().as_slice() != &footer[18..] {
            return Err(invalid("manifest root hash mismatch"));
        }
        let manifest: Manifest =
            serde_json::from_slice(&canonical).map_err(|error| invalid(error.to_string()))?;
        manifest.validate(manifest_offset)?;
        if serde_json::to_vec(&manifest).map_err(io::Error::other)? != canonical {
            return Err(invalid("manifest is not canonical"));
        }
        Ok(Self { source, manifest })
    }

    pub fn entries(&self) -> impl Iterator<Item = EntryInfo<'_>> {
        self.manifest.entries.iter().map(|entry| EntryInfo {
            path: &entry.path,
            size: entry.file.as_ref().map(|file| file.size),
        })
    }

    pub fn extract(&mut self, destination: &Path) -> io::Result<()> {
        if !self.manifest.folder {
            let file = self.manifest.entries[0].file.as_ref().unwrap();
            return write_file(&mut self.source, &self.manifest, file, destination);
        }

        require_new(destination)?;
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        builder.prefix(".holo-");
        let mut staging = builder.tempdir_in(parent(destination))?;
        for entry in &self.manifest.entries {
            let path = staging.path().join(&entry.path);
            match &entry.file {
                Some(file) => {
                    let mut output = File::create_new(path)?;
                    decode_file(&mut self.source, &self.manifest, file, &mut output)?;
                    output.sync_all()?;
                }
                None => fs::create_dir(path)?,
            }
        }
        renamore::rename_exclusive(staging.path(), destination)?;
        staging.disable_cleanup(true);
        Ok(())
    }

    pub fn extract_file(&mut self, name: &str, destination: &Path) -> io::Result<()> {
        let file = self
            .manifest
            .entries
            .iter()
            .find(|entry| entry.path == name)
            .and_then(|entry| entry.file.as_ref())
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "no file with that archive path"))?;
        write_file(&mut self.source, &self.manifest, file, destination)
    }
}

fn write_file<R: Read + Seek>(
    source: &mut R,
    manifest: &Manifest,
    file: &ArchivedFile,
    destination: &Path,
) -> io::Result<()> {
    require_new(destination)?;
    let mut staging = tempfile::NamedTempFile::new_in(parent(destination))?;
    decode_file(source, manifest, file, staging.as_file_mut())?;
    publish_file(staging, destination)
}

fn decode_file<R: Read + Seek>(
    source: &mut R,
    manifest: &Manifest,
    file: &ArchivedFile,
    mut output: impl Write,
) -> io::Result<()> {
    let mut digest = blake3::Hasher::new();
    let mut decompressor = zstd::bulk::Decompressor::new()?;
    decompressor.window_log_max(16)?;
    for &id in &file.chunks {
        let chunk = &manifest.chunks[id];
        let payload = recover_frame(source, chunk.offset, chunk.stored)?;
        let data = match chunk.codec {
            Codec::Raw => payload,
            Codec::Zstd => decompressor.decompress(&payload, chunk.size)?,
        };
        if data.len() != chunk.size || blake3::hash(&data).to_hex().as_str() != chunk.hash {
            return Err(invalid("decoded chunk does not match its manifest digest"));
        }
        digest.update(&data);
        output.write_all(&data)?;
    }
    if digest.finalize().to_hex().as_str() != file.hash {
        return Err(invalid("decoded file does not match its manifest digest"));
    }
    Ok(())
}

fn recover_frame(source: &mut (impl Read + Seek), start: u64, size: usize) -> io::Result<Vec<u8>> {
    source.seek(SeekFrom::Start(start))?;
    let mut frame = vec![0; protected_len(size)];
    source.read_exact(&mut frame)?;
    let recovered = unpack(&frame)?;
    if recovered.len() != size {
        return Err(invalid("recovered frame length mismatch"));
    }
    Ok(recovered)
}

pub fn write_recovered_bytes(destination: &Path, bytes: &[u8]) -> io::Result<()> {
    require_new(destination)?;
    let mut staging = tempfile::NamedTempFile::new_in(parent(destination))?;
    staging.write_all(bytes)?;
    publish_file(staging, destination)
}

fn publish_file(staging: tempfile::NamedTempFile, destination: &Path) -> io::Result<()> {
    staging.as_file().sync_all()?;
    // Keep the temporary path armed for cleanup if exclusive rename fails.
    let mut path = staging.into_temp_path();
    renamore::rename_exclusive(&path, destination)?;
    path.disable_cleanup(true);
    Ok(())
}

fn require_new(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
        Ok(_) => Err(io::Error::new(
            ErrorKind::AlreadyExists,
            "output already exists",
        )),
    }
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message.into())
}

#[cfg(test)]
mod tests;
