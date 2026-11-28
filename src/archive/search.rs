use std::io::{self, Read, Seek};

use super::Archive;

#[derive(Debug, PartialEq, Eq)]
pub struct TextHit {
    pub path: String,
    pub offset: u64,
}

#[derive(Debug, Default)]
pub struct TextSearch {
    pub hits: Vec<TextHit>,
    pub scanned_bytes: u64,
    pub truncated: bool,
}

impl<R: Read + Seek> Archive<R> {
    /// Search for an exact UTF-8 byte sequence in archive order.
    ///
    /// Offsets are zero-based. Matches can overlap and span chunks, but never
    /// span entries. The byte limit counts logical bytes inspected, and each
    /// touched chunk is verified before matching. An error discards the report.
    pub fn search_text(
        &mut self,
        query: &str,
        max_bytes: u64,
        max_hits: usize,
    ) -> io::Result<TextSearch> {
        if !(1..=4096).contains(&query.len()) || max_bytes == 0 || !(1..=1000).contains(&max_hits) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "search requires 1 to 4096 query bytes, a positive byte budget and 1 to 1000 hits",
            ));
        }
        let pattern = query.as_bytes();
        let mut prefixes = vec![0; pattern.len()];
        for i in 1..pattern.len() {
            prefixes[i] = advance(pattern, &prefixes, prefixes[i - 1], pattern[i]);
        }

        let mut report = TextSearch::default();
        let (manifest, mut reader) = self.parts();
        for entry in &manifest.entries {
            let Some(file) = &entry.file else { continue };
            let mut matched = 0;
            let mut offset = 0;
            for &id in &file.chunks {
                if report.scanned_bytes == max_bytes {
                    report.truncated = true;
                    return Ok(report);
                }
                let chunk = reader.decoded_chunk(id)?;
                let take = (chunk.len() as u64).min(max_bytes - report.scanned_bytes) as usize;
                for &byte in &chunk[..take] {
                    matched = advance(pattern, &prefixes, matched, byte);
                    offset += 1;
                    report.scanned_bytes += 1;
                    if matched == pattern.len() {
                        if report.hits.len() == max_hits {
                            report.truncated = true;
                            return Ok(report);
                        }
                        report.hits.push(TextHit {
                            path: entry.path.clone(),
                            offset: offset - pattern.len() as u64,
                        });
                        matched = prefixes[matched - 1];
                    }
                }
                if take < chunk.len() {
                    report.truncated = true;
                    return Ok(report);
                }
            }
        }
        Ok(report)
    }
}

fn advance(pattern: &[u8], prefixes: &[usize], mut matched: usize, byte: u8) -> usize {
    while matched > 0 && pattern[matched] != byte {
        matched = prefixes[matched - 1];
    }
    matched + usize::from(pattern[matched] == byte)
}
