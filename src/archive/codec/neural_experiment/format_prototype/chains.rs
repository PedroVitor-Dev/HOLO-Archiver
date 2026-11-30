//! How the depth limit of delta chains trades size for read cost and for the reach of one loss.

use std::collections::BTreeSet;
use std::env;
use std::io::{self, Cursor};
use std::time::Instant;

use super::super::cli_benchmark::families;
use super::super::corpus;
use super::delta::{Base, Policy};
use super::plan::{self, Plan};
use super::restore::Contents;
use super::{POOLED, env_number, quantiles, split};
use crate::MAX_INPUT;

/// Files lost with each set of chunks: those that reference one of the chunks or a chunk
/// chained to one of them. Returns the worst and the mean over the sets.
fn reach(plan: &Plan, sets: &[Vec<usize>]) -> (usize, f64) {
    let mut children = vec![Vec::new(); plan.chunks.len()];
    for (id, chunk) in plan.chunks.iter().enumerate() {
        if let Some(base) = chunk.base {
            children[base].push(id);
        }
    }
    let mut files_of = vec![Vec::new(); plan.chunks.len()];
    let files = plan.entries.iter().filter_map(|entry| entry.file.as_ref());
    for (index, file) in files.enumerate() {
        for &id in &file.chunks {
            files_of[id].push(index);
        }
    }
    let mut worst = 0;
    let mut total = 0;
    for set in sets {
        let mut lost = BTreeSet::new();
        let mut pending = set.clone();
        while let Some(id) = pending.pop() {
            lost.extend(files_of[id].iter().copied());
            pending.extend(children[id].iter().copied());
        }
        worst = worst.max(lost.len());
        total += lost.len();
    }
    (worst, total as f64 / sets.len().max(1) as f64)
}

/// Chunk IDs of each release-sized protection group, by the sealing rule.
fn release_groups(plan: &Plan) -> Vec<Vec<usize>> {
    let mut groups = vec![Vec::new()];
    let mut length = 0;
    for (id, chunk) in plan.chunks.iter().enumerate() {
        if length > 0 && length + chunk.payload.len() > MAX_INPUT {
            groups.push(Vec::new());
            length = 0;
        }
        length += chunk.payload.len();
        groups.last_mut().unwrap().push(id);
    }
    groups
}

#[test]
#[ignore = "delta chain depth against size, read cost and loss reach; run in release mode"]
fn format_prototype_delta_depth() -> io::Result<()> {
    let runs = env_number("HOLO_BENCH_RUNS", 3).max(1);
    let selected = env::var("HOLO_BENCH_FAMILIES").unwrap_or_else(|_| "versions".into());
    let samples = corpus::material()?;
    corpus::verify_manifest(&samples)?;
    let root = tempfile::tempdir()?;
    for family in families(&samples) {
        if !family.selected(Some(&selected)) {
            continue;
        }
        let input = root.path().join(family.name);
        family.write_to(&input)?;
        println!(
            "--- {}: {} files, {} B",
            family.name,
            family.files.len(),
            family.bytes()
        );
        println!(
            "{:>5} {:>10} {:>9} {:>6} {:>5} {:>9} {:>10} {:>10} {:>10} {:>9} {:>9}",
            "depth",
            "archive B",
            "payload",
            "deltas",
            "max",
            "decoded",
            "chunk max",
            "chunk mean",
            "group max",
            "pack ms",
            "read ms"
        );
        for depth in [0, 1, 2, 4, 8, 16, u8::MAX] {
            let policy = (depth > 0).then_some(Policy {
                base: Base::Edges,
                max_depth: depth,
            });
            let mut packs = Vec::new();
            let mut reads = Vec::new();
            let mut last = None;
            for _ in 0..runs {
                let started = Instant::now();
                let plan = plan::plan(&input, policy)?;
                let (bytes, _) = split::write(&plan, POOLED)?;
                packs.push(started.elapsed().as_secs_f64() * 1000.0);
                let started = Instant::now();
                let reader = split::Reader::open(Cursor::new(&bytes))?;
                let (info, entries) = (reader.info.clone(), reader.entries.clone());
                let restored = Contents::new(reader, info)?.restorable(&entries)?;
                reads.push(started.elapsed().as_secs_f64() * 1000.0);
                assert_eq!(restored, family.files.len());
                last = Some((plan, bytes));
            }
            let (plan, bytes) = last.unwrap();
            // Chunks decoded per extracted file, with a cold cache for each file.
            let mut amplification: f64 = 0.0;
            for file in plan.entries.iter().filter_map(|entry| entry.file.as_ref()) {
                let reader = split::Reader::open(Cursor::new(&bytes))?;
                let info = reader.info.clone();
                let mut contents = Contents::new(reader, info)?;
                assert!(contents.file(file, io::sink())?);
                amplification =
                    amplification.max(contents.decoded as f64 / file.chunks.len().max(1) as f64);
            }
            let singles: Vec<_> = (0..plan.chunks.len()).map(|id| vec![id]).collect();
            let (chunk_worst, chunk_mean) = reach(&plan, &singles);
            let (group_worst, _) = reach(&plan, &release_groups(&plan));
            println!(
                "{:>5} {:>10} {:>9} {:>6} {:>5} {:>8.2}x {:>10} {:>10.2} {:>10} {:>9.1} {:>9.1}",
                if depth == u8::MAX {
                    "∞".to_owned()
                } else {
                    depth.to_string()
                },
                bytes.len(),
                plan.payload_bytes(),
                plan.delta.chosen,
                plan.delta.deepest,
                amplification,
                chunk_worst,
                chunk_mean,
                group_worst,
                quantiles(packs).0,
                quantiles(reads).0
            );
        }
    }
    Ok(())
}
