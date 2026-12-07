use std::collections::HashSet;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Seek, Write};
use std::path::Path;

use super::protection::{STRIPE, write_stripe};
use super::split::SplitWriter;
use super::{
    Archive, GroupHealth, GroupState, invalid, parent, plan_files, publish_directory, publish_file,
    require_new, restore_tree, stage_directory,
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
        let mut split_groups = HashSet::new();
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
                    reader.reads.recovered = Some((group_id, outcome));
                }
            }
            let mut outcome = reader.recover(id)?;
            if let Some(layout) = reader.split
                && split_groups.insert(layout.group_of(id))
            {
                shared_reports.push(NamedGroup {
                    name: format!("group:{}", layout.group_of(id)),
                    health: outcome.health,
                    error: None,
                });
            }
            let error = outcome
                .bytes
                .take()
                .and_then(|bytes| reader.decode_payload(id, bytes).err());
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
        if !self.snapshots().is_empty() {
            return Err(invalid(
                "healing a file with snapshot history would discard its timeline; restore a snapshot into a new folder",
            ));
        }
        require_new(destination)?;
        self.check_dictionary()?;
        let mut staging = tempfile::NamedTempFile::new_in(parent(destination))?;
        if self.split.is_some() {
            let index = self.index_outcome()?.and_then(|outcome| outcome.bytes);
            self.write_split_copy(staging.as_file_mut(), index.as_deref())?;
        } else if let Some(descriptor) = self.manifest.index.clone() {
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

    /// A new 0.7 container with the same protection, chunks and metadata, rebuilt where damaged.
    pub(super) fn write_split_copy(
        &mut self,
        output: &mut File,
        index: Option<&[u8]>,
    ) -> io::Result<()> {
        let protection = self
            .split
            .as_ref()
            .and_then(|layout| layout.geometry.protection())
            .ok_or_else(|| invalid("unknown protection geometry"))?;
        let (manifest, mut reader) = self.parts();
        if index.is_none() && reader.split.is_some_and(|layout| layout.is_generation()) {
            let mut writer = super::split::generations::Writer::standalone(output, protection)?;
            for id in 0..manifest.chunks.len() {
                let (payload, _) = reader.recover(id)?.required(&format!("chunk:{id}"))?;
                writer.add_payload(&payload)?;
            }
            writer.finish_pack(manifest.clone())?;
            return Ok(());
        }
        let mut writer = SplitWriter::new(output, protection)?;
        if reader.split.is_some_and(|layout| layout.is_generation()) {
            return super::edit::flatten(writer, manifest, &mut reader, index);
        }
        for id in 0..manifest.chunks.len() {
            let (payload, _) = reader.recover(id)?.required(&format!("chunk:{id}"))?;
            writer.add(&payload)?;
        }
        writer.finish(manifest, index)?;
        Ok(())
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
        let files = self
            .manifest
            .entries
            .iter()
            .filter_map(|entry| entry.file.as_ref());
        plan_files(
            files
                .zip(&verification.files)
                .filter(|(_, health)| health.state != GroupState::Missing)
                .map(|(file, _)| file),
        );
        let mut reports = verification.files.into_iter();
        let mut report = SalvageReport {
            exported: 0,
            missing: Vec::new(),
        };
        let (manifest, mut reader) = self.parts();
        restore_tree(&mut reader, staging.path(), &manifest.entries, |_| {
            let health = reports.next().expect("verification covers all files");
            if health.state == GroupState::Missing {
                report.missing.push(health);
                return false;
            }
            report.exported += 1;
            true
        })?;
        publish_directory(staging, destination)?;
        Ok(report)
    }
}
