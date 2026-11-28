use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::super::{invalid, write_recovered_bytes};
use super::route::Domain;

const MAGIC: &[u8; 6] = b"HDICT\x01";
const PREFIX: usize = MAGIC.len() + 2;
const MAX_METADATA: usize = 2048;
const MAX_DICTIONARY: usize = 64 * 1024;
const MAX_PACKAGE: usize = PREFIX + MAX_METADATA + MAX_DICTIONARY + 32;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    architecture: String,
    domain: String,
    license: String,
    origin: String,
    size: usize,
}

pub struct Dictionary {
    package: Vec<u8>,
    data_start: usize,
    digest: blake3::Hash,
    metadata: Metadata,
    domain: Domain,
}

impl Dictionary {
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::parse(read_limited(path, MAX_PACKAGE)?)
    }

    pub fn create(
        raw: &Path,
        output: &Path,
        domain: Domain,
        license: &str,
        origin: &str,
    ) -> io::Result<Self> {
        let data = read_limited(raw, MAX_DICTIONARY)?;
        let metadata = Metadata {
            architecture: "zstd-dict-v1".into(),
            domain: domain.name().into(),
            license: license.into(),
            origin: origin.into(),
            size: data.len(),
        };
        validate_metadata(&metadata, data.len())?;
        let json = serde_json::to_vec(&metadata).map_err(io::Error::other)?;
        if json.len() > MAX_METADATA {
            return Err(invalid("dictionary metadata exceeds 2048 bytes"));
        }
        let mut package = Vec::with_capacity(PREFIX + json.len() + data.len() + 32);
        package.extend_from_slice(MAGIC);
        package.extend_from_slice(&(json.len() as u16).to_le_bytes());
        package.extend(json);
        package.extend(data);
        package.extend_from_slice(blake3::hash(&package).as_bytes());
        let package = Self::parse(package)?;
        write_recovered_bytes(output, &package.package)?;
        Ok(package)
    }

    fn parse(package: Vec<u8>) -> io::Result<Self> {
        if package.len() < PREFIX + 1 + 32 || !package.starts_with(MAGIC) {
            return Err(invalid("expected a version 1 .hdict package"));
        }
        let length = u16::from_le_bytes(package[6..PREFIX].try_into().unwrap()) as usize;
        let data_start = PREFIX + length;
        let end = package.len() - 32;
        let digest = blake3::hash(&package[..end]);
        if length > MAX_METADATA || data_start >= end || digest.as_bytes() != &package[end..] {
            return Err(invalid("invalid .hdict bounds or BLAKE3 digest"));
        }
        let json = &package[PREFIX..data_start];
        let metadata: Metadata =
            serde_json::from_slice(json).map_err(|error| invalid(error.to_string()))?;
        let domain = validate_metadata(&metadata, end - data_start)?;
        if serde_json::to_vec(&metadata).map_err(io::Error::other)? != json {
            return Err(invalid("noncanonical .hdict metadata"));
        }
        zstd::bulk::Decompressor::with_dictionary(&package[data_start..end])
            .map_err(|error| invalid(format!("invalid Zstd dictionary: {error}")))?;
        Ok(Self {
            package,
            data_start,
            digest,
            metadata,
            domain,
        })
    }

    pub fn import(&self, directory: &Path) -> io::Result<PathBuf> {
        fs::create_dir_all(directory)?;
        let path = directory.join(format!("{}.hdict", self.digest.to_hex()));
        match write_recovered_bytes(&path, &self.package) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                if Self::open(&path)?.digest != self.digest {
                    return Err(invalid(
                        "dictionary cache filename conflicts with its contents",
                    ));
                }
            }
            Err(error) => return Err(error),
        }
        Ok(path)
    }

    pub fn digest(&self) -> blake3::Hash {
        self.digest
    }

    pub fn domain(&self) -> Domain {
        self.domain
    }

    pub fn license(&self) -> &str {
        &self.metadata.license
    }

    pub fn origin(&self) -> &str {
        &self.metadata.origin
    }

    pub fn package_size(&self) -> usize {
        self.package.len()
    }

    pub fn bytes(&self) -> &[u8] {
        &self.package[self.data_start..self.package.len() - 32]
    }
}

pub(in crate::archive) fn check_digest(digest: &str) -> bool {
    blake3::Hash::from_hex(digest).is_ok_and(|hash| hash.to_hex().as_str() == digest)
}

pub(super) fn load_required(digest: &str, directory: Option<&Path>) -> io::Result<Dictionary> {
    let remedy = format!(
        "dictionary {digest} required; import its .hdict with 'holo dict import PACKAGE CACHE' and pass '--dict-dir CACHE'"
    );
    let path = directory
        .ok_or_else(|| io::Error::new(ErrorKind::NotFound, remedy.clone()))?
        .join(format!("{digest}.hdict"));
    let result = Dictionary::open(&path).map_err(|error| {
        let kind = if error.kind() == ErrorKind::NotFound {
            ErrorKind::NotFound
        } else {
            error.kind()
        };
        io::Error::new(kind, format!("{remedy}: {error}"))
    })?;
    if result.digest.to_hex().as_str() != digest {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!("{remedy}: cache contents have a different digest"),
        ));
    }
    Ok(result)
}

fn validate_metadata(metadata: &Metadata, actual_size: usize) -> io::Result<Domain> {
    if metadata.architecture != "zstd-dict-v1"
        || metadata.size != actual_size
        || !(1..=MAX_DICTIONARY).contains(&actual_size)
        || !valid_text(&metadata.license, 128)
        || !valid_text(&metadata.origin, 512)
    {
        return Err(invalid(
            "invalid .hdict architecture, size, license or origin",
        ));
    }
    Domain::parse(&metadata.domain)
}

fn valid_text(text: &str, max_len: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max_len && !text.chars().any(char::is_control)
}

fn read_limited(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(invalid("dictionary input must be a regular file"));
    }
    let mut bytes = Vec::new();
    file.take((limit + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(invalid("dictionary input exceeds its size limit"));
    }
    Ok(bytes)
}
