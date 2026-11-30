use std::fs;
use std::io::{self, Cursor};
use std::path::Path;
use std::time::Instant;

use super::{Trace, noise};
use crate::archive::writer::pack_v04;
use crate::archive::{Archive, GroupState, HEADER, pack_path};
use crate::{CAPSULE, SYMBOL, protected_len};

fn sources(root: &Path) -> io::Result<Vec<(&'static str, Vec<u8>)>> {
    let first = noise(120_000);
    let same_group = b"a short entry with bytes after the erased region\n".repeat(20);
    let samples = [
        ("a-first.bin", first),
        ("b-sibling.txt", same_group),
        ("c-unique.bin", variant(1, 610_000)),
        ("d-unique.bin", variant(2, 730_000)),
        ("e-unique.bin", variant(3, 510_000)),
    ];
    fs::create_dir(root)?;
    for (name, bytes) in &samples {
        fs::write(root.join(name), bytes)?;
    }
    Ok(samples.into())
}

fn variant(seed: u32, size: usize) -> Vec<u8> {
    let mut state = seed;
    (0..size)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        })
        .collect()
}

#[test]
fn shared_archive_keeps_selective_reads_and_repairs_across_groups() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let input = tmp.path().join("input");
    let samples = sources(&input)?;
    let original = tmp.path().join("original.holo");
    pack_path(&input, &original)?;
    let bytes = fs::read(&original)?;
    assert!(bytes.starts_with(HEADER));
    let mut archive = Archive::open(Trace {
        bytes: Cursor::new(bytes.clone()),
        reads: Vec::new(),
    })?;
    let layout = archive.shared.as_ref().unwrap();
    assert!(layout.groups.len() >= 7);
    let untouched = layout.groups.last().unwrap();
    let range = untouched.position..untouched.position + protected_len(untouched.length) as u64;
    archive.source.reads.clear();
    let mut preview = [0; 128];
    assert_eq!(
        archive.read_range(samples[0].0, 17, &mut preview)?,
        preview.len()
    );
    assert_eq!(preview, samples[0].1[17..145]);
    assert!(!archive.source.reads.is_empty());
    assert!(
        archive
            .source
            .reads
            .iter()
            .all(|read| { read.end <= range.start || read.start >= range.end })
    );
    archive.source.reads.clear();
    let output = tmp.path().join("selected.bin");
    archive.extract_file(samples[0].0, &output)?;
    assert_eq!(fs::read(output)?, samples[0].1);
    assert!(
        archive
            .source
            .reads
            .iter()
            .all(|read| read.end <= range.start || read.start >= range.end)
    );

    let mut damaged = bytes.clone();
    damaged[HEADER.len()..HEADER.len() + CAPSULE].fill(0);
    // Damage only a repair capsule in the final group. verify must still flag this.
    let repair_start = range.end as usize - CAPSULE;
    damaged[repair_start..range.end as usize].fill(0);
    let mut archive = Archive::open(Cursor::new(damaged))?;
    let report = archive.verify()?;
    assert_eq!(report.state(), GroupState::Recovered);
    assert_eq!(
        report
            .groups
            .iter()
            .filter(|group| group.name.starts_with("group:")
                && group.health.state == GroupState::Recovered)
            .count(),
        2
    );
    let healed = tmp.path().join("healed.holo");
    archive.heal(&healed)?;
    assert_eq!(fs::read(healed)?, bytes);

    let mut shifted = Archive::open(Cursor::new(&bytes[17..]))?;
    assert_eq!(shifted.verify()?.state(), GroupState::Recovered);
    let healed_shift = tmp.path().join("healed-shift.holo");
    shifted.heal(&healed_shift)?;
    assert_eq!(fs::read(healed_shift)?, bytes);
    Ok(())
}

#[test]
fn salvage_keeps_complete_entries_from_an_unrecoverable_shared_group() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let input = tmp.path().join("input");
    let samples = sources(&input)?;
    let original = tmp.path().join("original.holo");
    pack_path(&input, &original)?;
    let mut damaged = fs::read(original)?;
    let archive = Archive::open(Cursor::new(&damaged))?;
    let shared = archive.shared.as_ref().unwrap();
    let sibling_chunk = archive.manifest.entries[1].file.as_ref().unwrap().chunks[0];
    assert_eq!(shared.locations[sibling_chunk].group, 0);
    let group = &shared.groups[0];
    let symbols = protected_len(group.length) / CAPSULE;
    let lost = symbols - group.length.div_ceil(SYMBOL) + 1;
    assert!(lost * SYMBOL < samples[0].1.len());
    damaged[HEADER.len()..HEADER.len() + lost * CAPSULE].fill(0);
    let mut archive = Archive::open(Cursor::new(damaged))?;
    assert_eq!(archive.verify()?.state(), GroupState::Missing);
    let healed = tmp.path().join("healed.holo");
    assert!(archive.heal(&healed).is_err());
    assert!(!healed.exists());
    let output = tmp.path().join("salvaged");
    let report = archive.salvage(&output)?;
    assert_eq!(report.missing.len(), 1);
    assert_eq!(report.missing[0].path, samples[0].0);
    assert_eq!(report.exported, samples.len() - 1);
    for (name, bytes) in samples.iter().skip(1) {
        assert_eq!(fs::read(output.join(name))?, *bytes);
    }
    Ok(())
}

#[test]
fn sequential_extraction_reads_each_group_once_and_previews_stay_exact() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let input = tmp.path().join("input");
    let samples = sources(&input)?;
    let original = tmp.path().join("original.holo");
    pack_path(&input, &original)?;
    let mut archive = Archive::open(Trace {
        bytes: Cursor::new(fs::read(original)?),
        reads: Vec::new(),
    })?;
    let groups = archive.shared.as_ref().unwrap().groups.len();
    let chunks = archive.manifest.chunks.len();
    assert!(chunks > 2 * groups);

    archive.source.reads.clear();
    let restored = tmp.path().join("restored");
    archive.extract_directory(&restored)?;
    for (name, bytes) in &samples {
        assert_eq!(fs::read(restored.join(name))?, *bytes);
    }
    // The first chunk is read exactly, then each group needs one request for the rest.
    let reads = archive.source.reads.len();
    assert!(
        reads <= groups + 1,
        "{reads} reads, {groups} groups, {chunks} chunks"
    );

    let first = archive.manifest.entries[0]
        .file
        .as_ref()
        .unwrap()
        .chunks
        .clone();
    let boundary = archive.manifest.chunks[first[0]].size;
    archive.source.reads.clear();
    let mut preview = [0; 32];
    assert_eq!(
        archive.read_range(samples[0].0, (boundary - 8) as u64, &mut preview)?,
        preview.len()
    );
    assert_eq!(preview, samples[0].1[boundary - 8..boundary + 24]);
    let read: u64 = archive
        .source
        .reads
        .iter()
        .map(|range| range.end - range.start)
        .sum();
    // Both touched chunks are verified whole, but nothing beyond their capsules is fetched.
    let stored: usize = first[..2]
        .iter()
        .map(|&id| archive.manifest.chunks[id].stored)
        .sum();
    let limit = ((stored / SYMBOL + 4) * CAPSULE) as u64;
    assert!(
        read <= limit,
        "preview read {read} of at most {limit} bytes"
    );
    Ok(())
}

#[test]
#[ignore = "compare real archives and equal absolute capsule losses across multiple groups"]
fn measure_v05_multigroup() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let input = tmp.path().join("input");
    let samples = sources(&input)?;
    println!(
        "original = {} B",
        samples.iter().map(|(_, bytes)| bytes.len()).sum::<usize>()
    );
    for (name, pack) in [
        ("v0.4", pack_v04 as fn(&Path, &Path) -> _),
        ("v0.5", pack_path),
    ] {
        let path = tmp.path().join(format!("{name}.holo"));
        let start = Instant::now();
        let stats = pack(&input, &path)?;
        let pack_ms = start.elapsed().as_secs_f64() * 1000.0;
        let bytes = fs::read(path)?;
        let mut archive = Archive::open(Cursor::new(&bytes))?;
        let data_end = u64::from_le_bytes(archive.footer[6..14].try_into().unwrap()) as usize;
        let slots = (data_end - HEADER.len()) / CAPSULE;
        let groups = archive
            .shared
            .as_ref()
            .map_or(archive.manifest.chunks.len(), |layout| layout.groups.len());
        let restored = tmp.path().join(format!("{name}-restored"));
        let start = Instant::now();
        archive.extract(&restored)?;
        let unpack_ms = start.elapsed().as_secs_f64() * 1000.0;
        for (name, bytes) in &samples {
            assert_eq!(fs::read(restored.join(name))?, *bytes);
        }
        println!(
            "{name}: {} B, {groups} groups, {slots} data capsules, pack {pack_ms:.2} ms, unpack {unpack_ms:.2} ms",
            stats.archive_bytes
        );
        for count in [32, 64, 128] {
            for burst in [false, true] {
                let mut recovered = 0;
                let start = Instant::now();
                for seed in 1..=6_u32 {
                    let mut random = seed.wrapping_mul(0x1b56_c4e9);
                    let mut next = || {
                        random ^= random << 13;
                        random ^= random >> 17;
                        random ^= random << 5;
                        random as usize
                    };
                    let selected: Vec<_> = if burst {
                        let first = next() % (slots - count + 1);
                        (first..first + count).collect()
                    } else {
                        let mut targets: Vec<_> = (0..slots).collect();
                        for index in 0..count {
                            let pick = index + next() % (slots - index);
                            targets.swap(index, pick);
                        }
                        targets.truncate(count);
                        targets
                    };
                    let mut damaged = bytes.clone();
                    for slot in selected {
                        let offset = HEADER.len() + slot * CAPSULE;
                        damaged[offset..offset + CAPSULE].fill(0);
                    }
                    let status = Archive::open(Cursor::new(damaged))?.verify()?.state();
                    recovered += usize::from(status != GroupState::Missing);
                }
                let pattern = if burst { "burst" } else { "spread" };
                println!(
                    "{name}: {count} {pattern}, {recovered}/6 full restores, {:.2?} verify total",
                    start.elapsed()
                );
            }
        }
    }
    Ok(())
}
