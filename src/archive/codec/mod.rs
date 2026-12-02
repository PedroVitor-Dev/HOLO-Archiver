mod arithmetic;
mod columnar;
mod dictionary;
mod route;

use std::borrow::Cow;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{invalid, protected_len};
use arithmetic::{BytePredictor, Estimator};
use dictionary::load_required;
use route::classify;
pub(super) use route::packed_signature;

pub use dictionary::Dictionary;
pub(super) use dictionary::check_digest;
pub use route::Domain;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Coding {
    Raw,
    Zstd,
    ZstdDictionary,
    Arithmetic,
    Columnar,
    ColumnarDrift,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum LegacyCodec {
    Raw,
    Zstd,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Codec {
    Legacy(LegacyCodec),
    Id(u16),
}

impl Coding {
    pub(super) fn tag(self) -> Codec {
        Codec::Id(match self {
            Self::Raw => 0,
            Self::Zstd => 1,
            Self::ZstdDictionary => 2,
            Self::Arithmetic => 3,
            Self::Columnar => 4,
            Self::ColumnarDrift => 5,
        })
    }
}

impl Codec {
    pub(super) fn coding(self) -> io::Result<Coding> {
        match self {
            Self::Legacy(LegacyCodec::Raw) | Self::Id(0) => Ok(Coding::Raw),
            Self::Legacy(LegacyCodec::Zstd) | Self::Id(1) => Ok(Coding::Zstd),
            Self::Id(2) => Ok(Coding::ZstdDictionary),
            Self::Id(3) => Ok(Coding::Arithmetic),
            Self::Id(4) => Ok(Coding::Columnar),
            Self::Id(5) => Ok(Coding::ColumnarDrift),
            Self::Id(id) => Err(invalid(format!("unsupported block codec ID {id}"))),
        }
    }
}

#[derive(Debug, Default)]
pub struct RoutingStats {
    pub raw: usize,
    pub zstd: usize,
    pub dictionary: usize,
    pub arithmetic: usize,
    pub arithmetic_trials: usize,
    pub columnar: usize,
    pub columnar_trials: usize,
    pub columnar_drift: usize,
    pub packed_bypass: usize,
    pub entropy_bypass: usize,
}

pub(super) struct BlockEncoder<'a> {
    zstd: zstd::bulk::Compressor<'static>,
    dictionary: Option<(&'a Dictionary, zstd::bulk::Compressor<'static>)>,
    estimator: Estimator,
    pub stats: RoutingStats,
    pub structured: bool,
}

impl<'a> BlockEncoder<'a> {
    pub(super) fn new(dictionary: Option<&'a Dictionary>, level: i32) -> io::Result<Self> {
        let dictionary = dictionary
            .map(|dict| {
                zstd::bulk::Compressor::with_dictionary(level, dict.bytes())
                    .map(|codec| (dict, codec))
            })
            .transpose()?;
        Ok(Self {
            zstd: zstd::bulk::Compressor::new(level)?,
            dictionary,
            estimator: Estimator::new(),
            stats: RoutingStats::default(),
            structured: false,
        })
    }

    pub(super) fn encode<'b>(
        &mut self,
        path: &str,
        data: &'b [u8],
        packed: bool,
    ) -> io::Result<(Coding, Cow<'b, [u8]>)> {
        let (domain, high_entropy) = classify(path, data);
        if packed && high_entropy {
            self.stats.packed_bypass += 1;
            self.stats.raw += 1;
            return Ok((Coding::Raw, Cow::Borrowed(data)));
        }
        let dictionary_matches = !packed
            && self.dictionary.as_ref().is_some_and(|(dictionary, _)| {
                dictionary.domain() == Domain::General || dictionary.domain() == domain
            });
        let opaque = high_entropy && domain == Domain::Binary;
        if opaque && !dictionary_matches {
            self.stats.entropy_bypass += 1;
            self.stats.raw += 1;
            return Ok((Coding::Raw, Cow::Borrowed(data)));
        }

        let mut selected = (Coding::Raw, Cow::Borrowed(data));
        if !opaque {
            let compressed = self.zstd.compress(data)?;
            if savings(&selected.1, &compressed) {
                selected = (Coding::Zstd, Cow::Owned(compressed));
            }
        }
        if dictionary_matches
            && let Some((_, compressor)) = &mut self.dictionary
            && protected_len(selected.1.len()) > protected_len(1)
        {
            let candidate = compressor.compress(data)?;
            // A first dependency can cross a manifest segment boundary and add one small frame.
            let reserve = if self.stats.dictionary == 0 {
                protected_len(1)
            } else {
                0
            };
            if candidate.len() < selected.1.len()
                && protected_len(candidate.len()) + reserve < protected_len(selected.1.len())
            {
                selected = (Coding::ZstdDictionary, Cow::Owned(candidate));
            }
        }
        if self.structured
            && !packed
            && domain.is_text()
            && columnar::eligible(path, data.len())
            && columnar::worth_trying(data)
        {
            self.stats.columnar_trials += 1;
            let (codec, payload) = if let Some(payload) = columnar::compress(data, &mut self.zstd)?
            {
                (Coding::Columnar, Some(payload))
            } else {
                (
                    Coding::ColumnarDrift,
                    columnar::compress_drift(data, &mut self.zstd)?,
                )
            };
            if let Some(candidate) = payload
                && candidate.len() + (selected.1.len() / 10).max(128) <= selected.1.len()
            {
                selected = (codec, Cow::Owned(candidate));
            }
        }
        if !matches!(selected.0, Coding::Columnar | Coding::ColumnarDrift)
            && !packed
            && domain.is_text()
            && data.len() >= 1024
            && protected_len(selected.1.len()) > protected_len(1)
        {
            // The estimate is a lower bound, so skipping on it never changes the choice.
            let probe_wins = if data.len() <= 4096 {
                true
            } else {
                let probe = &data[..4096];
                let baseline = self.zstd.compress(probe)?;
                self.estimator
                    .minimum_size(probe)
                    .is_none_or(|size| size < baseline.len())
                    && arithmetic::encode(probe, BytePredictor::new(), baseline.len()).is_some()
            };
            if probe_wins && !self.arithmetic_cannot_save(data, selected.1.len()) {
                self.stats.arithmetic_trials += 1;
                if let Some(candidate) =
                    arithmetic::encode(data, BytePredictor::new(), selected.1.len())
                    && savings(&selected.1, &candidate)
                {
                    selected = (Coding::Arithmetic, Cow::Owned(candidate));
                }
            }
        }
        match selected.0 {
            Coding::Raw => self.stats.raw += 1,
            Coding::Zstd => self.stats.zstd += 1,
            Coding::ZstdDictionary => self.stats.dictionary += 1,
            Coding::Arithmetic => self.stats.arithmetic += 1,
            Coding::Columnar => self.stats.columnar += 1,
            Coding::ColumnarDrift => {
                self.stats.columnar += 1;
                self.stats.columnar_drift += 1;
            }
        }
        Ok(selected)
    }
}

impl BlockEncoder<'_> {
    /// Whether even the smallest possible arithmetic payload would fail `savings`.
    fn arithmetic_cannot_save(&mut self, data: &[u8], current: usize) -> bool {
        self.estimator
            .minimum_size(data)
            .is_some_and(|size| size >= current || protected_len(size) >= protected_len(current))
    }
}

fn savings(previous: &[u8], candidate: &[u8]) -> bool {
    candidate.len() < previous.len()
        && protected_len(candidate.len()) < protected_len(previous.len())
}

pub(super) struct BlockDecoder {
    zstd: zstd::bulk::Decompressor<'static>,
    dictionary: Option<zstd::bulk::Decompressor<'static>>,
    dictionary_dir: Option<PathBuf>,
    dictionary_digest: Option<String>,
    dictionary_error: Option<(io::ErrorKind, String)>,
}

impl BlockDecoder {
    pub(super) fn new(digest: Option<&str>, directory: Option<&Path>) -> io::Result<Self> {
        let mut zstd = zstd::bulk::Decompressor::new()?;
        zstd.window_log_max(16)?;
        Ok(Self {
            zstd,
            dictionary: None,
            dictionary_dir: directory.map(Path::to_owned),
            dictionary_digest: digest.map(str::to_owned),
            dictionary_error: None,
        })
    }

    pub(super) fn require_dictionary(&mut self) -> io::Result<()> {
        if self.dictionary.is_some() || self.dictionary_digest.is_none() {
            return Ok(());
        }
        if let Some((kind, message)) = &self.dictionary_error {
            return Err(io::Error::new(*kind, message.clone()));
        }
        let digest = self.dictionary_digest.as_deref().unwrap();
        let loaded = load_required(digest, self.dictionary_dir.as_deref()).and_then(|dict| {
            let mut decoder = zstd::bulk::Decompressor::with_dictionary(dict.bytes())?;
            decoder.window_log_max(16)?;
            Ok(decoder)
        });
        match loaded {
            Ok(decoder) => {
                self.dictionary = Some(decoder);
                Ok(())
            }
            Err(error) => {
                self.dictionary_error = Some((error.kind(), error.to_string()));
                Err(error)
            }
        }
    }

    pub(super) fn directory(&self) -> Option<&Path> {
        self.dictionary_dir.as_deref()
    }

    pub(super) fn decode(
        &mut self,
        codec: Coding,
        data: Vec<u8>,
        size: usize,
    ) -> io::Result<Vec<u8>> {
        match codec {
            Coding::Raw => Ok(data),
            Coding::Arithmetic => arithmetic::decode(&data, size, BytePredictor::new()),
            Coding::Columnar => columnar::decompress(&data, size),
            Coding::ColumnarDrift => columnar::decompress_drift(&data, size),
            Coding::Zstd => self
                .zstd
                .decompress(&data, size)
                .map_err(|error| invalid(error.to_string())),
            Coding::ZstdDictionary => {
                self.require_dictionary()?;
                self.dictionary
                    .as_mut()
                    .ok_or_else(|| invalid("missing dictionary manifest reference"))?
                    .decompress(&data, size)
                    .map_err(|error| invalid(error.to_string()))
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod neural_experiment;
