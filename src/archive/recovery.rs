use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Seek, Write};
use std::path::Path;

use super::protection::{STRIPE, write_stripe};
use super::{
    Archive, GroupHealth, GroupState, decode_chunk, invalid, parent, publish_directory,
    publish_file, require_new, stage_directory,
};
use crate::{MAX_INPUT, pack};

#[derive(Clone, Debug)]
pub struct NamedGroup {
    pub name: String,
    pub health: GroupHealth,
    pub error: Option<String>,
}

#[derive(Debug)]
pub struct FileHealth {
    pub path: String,
    pub state: GroupState,
    pub missing_chunks: Vec<usize>,
    pub error: Option<String>,
}

#[derive(Debug)]
pub struct Verification {
    pub header_intact: bool,
    pub groups: Vec<NamedGroup>,
    pub files: Vec<FileHealth>,
}

impl Verification {
    pub fn state(&self) -> GroupState {
        let mut states = self
            .groups
            .iter()
            .map(|group| group.health.state)
            .chain(self.files.iter().map(|file| file.state));
        let all_intact = states.all(|state| state == GroupState::Intact);
        if all_intact && self.header_intact {
            GroupState::Intact
        } else if self
            .groups
            .iter()
            .any(|group| group.health.state == GroupState::Missing)
            || self
                .files
                .iter()
                .any(|file| file.state == GroupState::Missing)
        {
            GroupState::Missing
        } else {
            GroupState::Recovered
        }
    }
}

#[derive(Debug)]
pub struct SalvageReport {
    pub exported: usize,
    pub missing: Vec<FileHealth>,
}

impl<R: Read + Seek> Archive<R> {
    pub fn verify(&mut self) -> io::Result<Verification> {
        let mut report = Verification {
            header_intact: self.header_intact,
            groups: self.metadata_health.clone(),
            files: Vec::new(),
        };
        if let Some(outcome) = self.index_outcome()? {
            report.groups.push(NamedGroup {
                name: "semantic-index".into(),
                health: outcome.health,
                error: None,
            });
        }
        let first_chunk = report.groups.len();
        let (manifest, mut reader) = self.parts();
        let mut shared_reports = Vec::new();
        for id in 0..manifest.chunks.len() {
            if let Some(layout) = reader.shared {
                let group_id = layout.locations[id].group;
                if group_id == shared_reports.len() {
                    let outcome = layout.groups[group_id].recover(reader.source, reader.end)?;
                    shared_reports.push(NamedGroup {
                        name: format!("group:{group_id}"),
                        health: outcome.health,
                        error: None,
                    });
                    reader.cached_group = Some((group_id, outcome));
                }
            }
            let mut outcome = reader.recover(id)?;
            let error = outcome
                .bytes
                .take()
                .and_then(|bytes| decode_chunk(&manifest.chunks[id], bytes, reader.decoder).err());
            if error.is_some() {
                outcome.health.state = GroupState::Missing;
            }
            report.groups.push(NamedGroup {
                name: format!("chunk:{id}"),
                health: outcome.health,
                error: error.map(|error| error.to_string()),
            });
        }

        report.groups.extend(shared_reports);

        for entry in &manifest.entries {
            let Some(file) = &entry.file else { continue };
            let mut missing_chunks: Vec<_> = file
                .chunks
                .iter()
                .copied()
                .filter(|&id| report.groups[first_chunk + id].health.state == GroupState::Missing)
                .collect();
            missing_chunks.sort_unstable();
            missing_chunks.dedup();
            let (state, error) = if !missing_chunks.is_empty() {
                let reason = missing_chunks
                    .iter()
                    .find_map(|&id| report.groups[first_chunk + id].error.clone());
                (
                    GroupState::Missing,
                    Some(
                        reason
                            .unwrap_or_else(|| "one or more protection groups are missing".into()),
                    ),
                )
            } else {
                match reader.decode(file, io::sink()) {
                    Ok(()) => {
                        let recovered = file.chunks.iter().any(|&id| {
                            report.groups[first_chunk + id].health.state == GroupState::Recovered
                        });
                        (
                            if recovered {
                                GroupState::Recovered
                            } else {
                                GroupState::Intact
                            },
                            None,
                        )
                    }
                    Err(error) if error.kind() == ErrorKind::InvalidData => {
                        (GroupState::Missing, Some(error.to_string()))
                    }
                    Err(error) => return Err(error),
                }
            };
            report.files.push(FileHealth {
                path: entry.path.clone(),
                state,
                missing_chunks,
                error,
            });
        }
        Ok(report)
    }

    pub fn heal(&mut self, destination: &Path) -> io::Result<()> {
        require_new(destination)?;
        self.check_dictionary()?;
        let mut staging = tempfile::NamedTempFile::new_in(parent(destination))?;
        if let Some(descriptor) = self.manifest.index.clone() {
            let bytes = self.index_outcome()?.and_then(|outcome| outcome.bytes);
            self.write_indexed_copy(
                staging.as_file_mut(),
                bytes.as_deref().map(|bytes| (descriptor, bytes)),
            )?;
        } else {
            staging.write_all(&self.footer[..6])?;
            self.write_data_groups(staging.as_file_mut())?;
            for segment in self.canonical.chunks(MAX_INPUT) {
                staging.write_all(&pack(segment)?)?;
            }
            staging.write_all(&pack(&self.footer)?)?;
        }
        let report =
            Archive::open_with_dictionary_dir(staging.reopen()?, self.decoder.directory())?
                .verify()?;
        if report.state() != GroupState::Intact {
            let error = report
                .groups
                .iter()
                .find_map(|group| group.error.as_deref())
                .unwrap_or("repaired archive failed full verification");
            return Err(invalid(error));
        }
        publish_file(staging, destination)
    }

    pub(super) fn write_data_groups(&mut self, output: &mut impl Write) -> io::Result<()> {
        if let Some(layout) = &self.shared {
            for (id, group) in layout.groups.iter().enumerate() {
                let (payload, _) = group
                    .recover(&mut self.source, self.end)?
                    .required(&format!("group:{id}"))?;
                output.write_all(&pack(&payload)?)?;
            }
        } else {
            let width = if self.interleaved { STRIPE } else { 1 };
            let (manifest, mut reader) = self.parts();
            for start in (0..manifest.chunks.len()).step_by(width) {
                let mut frames = Vec::with_capacity(width);
                for id in start..(start + width).min(manifest.chunks.len()) {
                    let (payload, _) = reader.recover(id)?.required(&format!("chunk:{id}"))?;
                    frames.push(pack(&payload)?);
                }
                write_stripe(&mut *output, &frames)?;
            }
        }
        Ok(())
    }

    pub fn salvage(&mut self, destination: &Path) -> io::Result<SalvageReport> {
        let staging = stage_directory(destination)?;
        let verification = self.verify()?;
        let mut reports = verification.files.into_iter();
        let mut report = SalvageReport {
            exported: 0,
            missing: Vec::new(),
        };
        let (manifest, mut reader) = self.parts();
        for entry in &manifest.entries {
            let path = staging.path().join(&entry.path);
            if let Some(file) = &entry.file {
                let health = reports.next().expect("verification covers all files");
                if health.state == GroupState::Missing {
                    report.missing.push(health);
                    continue;
                }
                let mut output = File::create_new(path)?;
                reader.decode(file, &mut output)?;
                output.sync_all()?;
                report.exported += 1;
            } else {
                fs::create_dir(path)?;
            }
        }
        publish_directory(staging, destination)?;
        Ok(report)
    }
}
