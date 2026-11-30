//! Entrega 3: bench prototypes of the next container, measured against the release format.
//!
//! One front end plans every variant with the walk order, FastCDC chunking, deduplication and
//! block routing of the CLI, optionally followed by a delta stage. The plan is then written in
//! the release container or in the split container. Every variant packs from and restores to
//! disk in this process, and each restored tree is checked byte for byte. The damage matrix
//! uses the patterns of the v0.3 and v0.5 matrices with two budgets: the bytes the release
//! archive loses, as v0.5 compared layouts, and the same share of each archive, as v0.3 and
//! the RAR recovery record do. Nothing here changes what `pack` writes.

mod chains;
mod current;
mod delta;
mod plan;
mod restore;
mod split;

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{self, Cursor, Write};
use std::ops::Range;
use std::path::Path;
use std::time::Instant;

use serde::Serialize;

use super::cli_benchmark::{Family, damage, families, matches_tree, rank};
use super::corpus;
use crate::CAPSULE;
use crate::archive::{Archive, GroupState, PackOptions, pack_path_with_options, publish_file};
use delta::{Base, Policy};
use plan::DeltaStats;
use restore::Contents;
use split::Geometry;

#[derive(Clone, Copy)]
enum Container {
    Current,
    Split(Geometry),
}

#[derive(Clone, Copy)]
struct Variant {
    name: &'static str,
    container: Container,
    delta: Option<Policy>,
}

/// Bases found by edge fingerprints, with chains of up to eight deltas.
const EDGES: Policy = Policy {
    base: Base::Edges,
    max_depth: 8,
};

/// Groups of up to 4 MiB of payload, so damage anywhere draws on a larger repair budget.
const POOLED: Geometry = Geometry {
    group_limit: 4 << 20,
    ..Geometry::CURRENT
};

/// Every variant the bench knows. `HOLO_BENCH_VARIANTS` picks some; `atual` always runs first,
/// since it sets the damage budget and must match the release archive.
const CATALOG: [Variant; 14] = [
    Variant {
        name: "atual",
        container: Container::Current,
        delta: None,
    },
    Variant {
        name: "layout",
        container: Container::Split(Geometry::CURRENT),
        delta: None,
    },
    Variant {
        name: "agrupado",
        container: Container::Split(POOLED),
        delta: None,
    },
    Variant {
        name: "delta",
        container: Container::Current,
        delta: Some(EDGES),
    },
    Variant {
        name: "combinado",
        container: Container::Split(POOLED),
        delta: Some(EDGES),
    },
    Variant {
        name: "combinado-256k",
        container: Container::Split(Geometry::CURRENT),
        delta: Some(EDGES),
    },
    Variant {
        name: "delta-amostrado",
        container: Container::Current,
        delta: Some(Policy {
            base: Base::Sampled,
            ..EDGES
        }),
    },
    Variant {
        name: "contexto",
        container: Container::Split(POOLED),
        delta: Some(Policy {
            base: Base::Previous,
            ..EDGES
        }),
    },
    Variant {
        name: "agrupado-k4",
        container: Container::Split(Geometry {
            divisor: 4,
            ..POOLED
        }),
        delta: None,
    },
    Variant {
        name: "agrupado-1m",
        container: Container::Split(Geometry {
            group_limit: 1 << 20,
            ..Geometry::CURRENT
        }),
        delta: None,
    },
    Variant {
        name: "agrupado-2m",
        container: Container::Split(Geometry {
            group_limit: 2 << 20,
            ..Geometry::CURRENT
        }),
        delta: None,
    },
    Variant {
        name: "equilibrado-1m",
        container: Container::Split(Geometry {
            group_limit: 1 << 20,
            balanced: true,
            ..Geometry::CURRENT
        }),
        delta: None,
    },
    Variant {
        name: "equilibrado-2m",
        container: Container::Split(Geometry {
            group_limit: 2 << 20,
            balanced: true,
            ..Geometry::CURRENT
        }),
        delta: None,
    },
    Variant {
        name: "equilibrado-4m",
        container: Container::Split(Geometry {
            balanced: true,
            ..POOLED
        }),
        delta: None,
    },
];

fn variants() -> Vec<Variant> {
    let list = env::var("HOLO_BENCH_VARIANTS")
        .unwrap_or_else(|_| "layout,agrupado,delta,combinado".into());
    let mut selected = vec![CATALOG[0]];
    selected.extend(
        CATALOG[1..]
            .iter()
            .filter(|variant| list.split(',').any(|name| name == variant.name))
            .copied(),
    );
    selected
}

/// Byte ranges a damage pattern can target in one archive.
struct Target {
    /// Erasure units of the data area, source and repair, with their group.
    units: Vec<(Range<usize>, usize)>,
    repairs: Vec<Range<usize>>,
    /// The physical span of the data area, for bursts.
    data: Range<usize>,
    /// Metadata capsules.
    metadata: Vec<Range<usize>>,
    /// The manifest of the release container, or copy A of the split container.
    primary: Range<usize>,
    /// Starts of regions and groups, for bursts that cross them.
    boundaries: Vec<usize>,
}

impl Target {
    fn unit(&self) -> usize {
        self.units
            .iter()
            .map(|(range, _)| range.len())
            .max()
            .unwrap_or(1)
    }
}

#[derive(Clone, Copy, Default, Serialize)]
struct Parts {
    archive: usize,
    payload: usize,
    /// Capsule headers, repair symbols and padding of the data area.
    protection: usize,
    /// Header, manifest, footer, integrity map and their protection.
    metadata: usize,
    /// Integrity map bytes, inside the metadata.
    map: usize,
}

struct Built {
    bytes: Vec<u8>,
    target: Target,
    parts: Parts,
    delta: DeltaStats,
    files: usize,
}

fn steps(range: &Range<usize>, unit: usize) -> impl Iterator<Item = Range<usize>> + '_ {
    (range.start..range.end)
        .step_by(unit)
        .map(move |start| start..(start + unit).min(range.end))
}

fn build(variant: Variant, input: &Path) -> io::Result<Built> {
    let plan = plan::plan(input, variant.delta)?;
    let payload = plan.payload_bytes();
    let files = plan
        .entries
        .iter()
        .filter(|entry| entry.file.is_some())
        .count();
    let (bytes, target, protection, map) = match variant.container {
        Container::Current => {
            let (bytes, regions) = current::write(&plan)?;
            let mut units = Vec::new();
            let mut repairs = Vec::new();
            for (group, (source, repair)) in regions.groups.iter().enumerate() {
                units.extend(steps(source, CAPSULE).map(|unit| (unit, group)));
                units.extend(steps(repair, CAPSULE).map(|unit| (unit, group)));
                repairs.extend(steps(repair, CAPSULE));
            }
            let data = crate::archive::HEADER.len()..regions.manifest.start;
            let mut boundaries: Vec<_> = regions.groups[1..]
                .iter()
                .map(|(source, _)| source.start)
                .collect();
            boundaries.extend([regions.manifest.start, regions.footer.start]);
            let target = Target {
                units,
                repairs,
                metadata: steps(&(regions.manifest.start..bytes.len()), CAPSULE).collect(),
                primary: regions.manifest.clone(),
                data: data.clone(),
                boundaries,
            };
            (bytes, target, data.len() - payload, 0)
        }
        Container::Split(geometry) => {
            let (bytes, regions) = split::write(&plan, geometry)?;
            let mut units = Vec::new();
            let mut repairs = Vec::new();
            for (group, span) in regions.groups.iter().enumerate() {
                units.extend(steps(&span.source, split::SYMBOL).map(|unit| (unit, group)));
                units.extend(steps(&span.parity, split::SYMBOL).map(|unit| (unit, group)));
                repairs.extend(steps(&span.parity, split::SYMBOL));
            }
            let mut boundaries: Vec<_> = regions.groups[1..]
                .iter()
                .map(|span| span.source.start)
                .collect();
            boundaries.extend([regions.copy_a.start, regions.copy_a.end]);
            boundaries.extend(regions.groups[1..].iter().map(|span| span.parity.start));
            boundaries.push(regions.copy_b.start);
            let mut metadata: Vec<_> = steps(&regions.copy_a, split::META_CAPSULE).collect();
            metadata.extend(steps(&regions.copy_b, split::META_CAPSULE));
            let target = Target {
                units,
                repairs,
                data: split::HEADER_LEN..regions.copy_b.start,
                metadata,
                primary: regions.copy_a.clone(),
                boundaries,
            };
            (bytes, target, regions.parity.len(), regions.map)
        }
    };
    let parts = Parts {
        archive: bytes.len(),
        payload,
        protection,
        metadata: bytes.len() - payload - protection,
        map,
    };
    Ok(Built {
        bytes,
        target,
        parts,
        delta: plan.delta,
        files,
    })
}

/// Pack like the CLI: a temporary file next to the destination, flushed, then renamed.
fn pack(variant: Variant, input: &Path, archive: &Path) -> io::Result<Built> {
    let built = build(variant, input)?;
    let mut staging = tempfile::NamedTempFile::new_in(archive.parent().unwrap())?;
    staging.write_all(&built.bytes)?;
    publish_file(staging, archive)?;
    Ok(built)
}

/// Extract one file like `extract`, returning how many chunks it decoded, bases included.
fn extract_one(variant: Variant, archive: &Path, name: &str, output: &Path) -> io::Result<usize> {
    fn run<P: restore::Payloads>(
        payloads: P,
        info: Vec<restore::ChunkInfo>,
        entries: &[plan::Entry],
        name: &str,
        output: &Path,
    ) -> io::Result<usize> {
        let file = entries
            .iter()
            .find(|entry| entry.path == name)
            .and_then(|entry| entry.file.as_ref())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such file"))?;
        let mut contents = Contents::new(payloads, info)?;
        let mut staging = tempfile::NamedTempFile::new_in(output.parent().unwrap())?;
        if !contents.file(file, staging.as_file_mut())? {
            return Err(io::Error::other("extracted file is incomplete"));
        }
        publish_file(staging, output)?;
        Ok(contents.decoded)
    }
    let source = fs::File::open(archive)?;
    match variant.container {
        Container::Current => {
            let mut reader = current::Reader::open(source)?;
            reader.read_ahead = false;
            let (info, entries) = (reader.info.clone(), reader.entries.clone());
            run(reader, info, &entries, name, output)
        }
        Container::Split(_) => {
            let mut reader = split::Reader::open(source)?;
            reader.read_ahead = false;
            let (info, entries) = (reader.info.clone(), reader.entries.clone());
            run(reader, info, &entries, name, output)
        }
    }
}

fn unpack(variant: Variant, archive: &Path, output: &Path) -> io::Result<()> {
    let source = fs::File::open(archive)?;
    match variant.container {
        Container::Current => {
            let reader = current::Reader::open(source)?;
            let (info, entries) = (reader.info.clone(), reader.entries.clone());
            Contents::new(reader, info)?.restore(&entries, output)
        }
        Container::Split(_) => {
            let reader = split::Reader::open(source)?;
            let (info, entries) = (reader.info.clone(), reader.entries.clone());
            Contents::new(reader, info)?.restore(&entries, output)
        }
    }
}

/// Files a reader restores from damaged bytes, with every digest checked.
fn restorable(variant: Variant, bytes: &[u8]) -> usize {
    let result = match variant.container {
        Container::Current => current::Reader::open(Cursor::new(bytes)).and_then(|reader| {
            let (info, entries) = (reader.info.clone(), reader.entries.clone());
            Contents::new(reader, info)?.restorable(&entries)
        }),
        Container::Split(_) => split::Reader::open(Cursor::new(bytes)).and_then(|reader| {
            let (info, entries) = (reader.info.clone(), reader.entries.clone());
            Contents::new(reader, info)?.restorable(&entries)
        }),
    };
    result.unwrap_or_else(|error| {
        if env::var_os("HOLO_BENCH_DEBUG").is_some() {
            println!("    {}: {error}", variant.name);
        }
        0
    })
}

/// What the release reader restores from the same damaged bytes.
fn release_restorable(bytes: &[u8]) -> usize {
    let Ok(mut archive) = Archive::open(Cursor::new(bytes)) else {
        return 0;
    };
    archive.verify().map_or(0, |report| {
        report
            .files
            .iter()
            .filter(|file| file.state != GroupState::Missing)
            .count()
    })
}

/// Whether a full check reports damage that it could still repair.
fn detects_damage(variant: Variant, bytes: &[u8]) -> bool {
    match variant.container {
        Container::Current => current::Reader::open(Cursor::new(bytes))
            .and_then(|mut reader| reader.verify())
            .is_ok_and(|state| state == GroupState::Recovered),
        Container::Split(_) => split::Reader::open(Cursor::new(bytes))
            .and_then(|mut reader| reader.verify())
            .is_ok_and(|health| health.damaged_symbols > 0 && health.missing_groups == 0),
    }
}

/// A damage pattern. Data patterns take thousandths of the data area.
#[derive(Clone, Copy, Debug)]
enum Damage {
    Spread(usize),
    Burst(usize),
    Concentrated(usize),
    Crossing(usize),
    Tail,
    Head,
    MetadataHalf,
    Primary,
    Repairs,
    Insert,
    Delete,
    Prefix,
    Truncate,
}

impl Damage {
    fn label(self) -> String {
        let percent = |permille: usize| format!("{}%", permille as f64 / 10.0);
        match self {
            Self::Spread(permille) => format!("dados sorteados {}", percent(permille)),
            Self::Burst(permille) => format!("dados contíguos {}", percent(permille)),
            Self::Concentrated(permille) => format!("concentrado por grupo {}", percent(permille)),
            Self::Crossing(permille) => {
                format!("rajada {} sobre cada fronteira", percent(permille))
            }
            Self::Tail => "fim do arquivo".into(),
            Self::Head => "primeiros 4 KiB".into(),
            Self::MetadataHalf => "metade das cápsulas de metadados".into(),
            Self::Primary => "manifesto ou cópia A inteira".into(),
            Self::Repairs => "todos os reparos".into(),
            Self::Insert => "inserção de 777 B no meio".into(),
            Self::Delete => "remoção de 433 B no meio".into(),
            Self::Prefix => "perda de 1.139 B no início".into(),
            Self::Truncate => "perda de 1.119 B no fim".into(),
        }
    }

    fn seeded(self) -> bool {
        matches!(
            self,
            Self::Spread(_) | Self::Burst(_) | Self::Concentrated(_) | Self::MetadataHalf
        )
    }
}

/// Patterns whose size follows the budget.
const SCALED: [Damage; 14] = [
    Damage::Spread(50),
    Damage::Spread(100),
    Damage::Spread(200),
    Damage::Spread(300),
    Damage::Burst(50),
    Damage::Burst(100),
    Damage::Burst(200),
    Damage::Burst(300),
    Damage::Concentrated(50),
    Damage::Concentrated(100),
    Damage::Concentrated(200),
    Damage::Concentrated(300),
    Damage::Crossing(100),
    Damage::Tail,
];

/// Patterns of fixed size or tied to one region.
const FIXED: [Damage; 8] = [
    Damage::Head,
    Damage::MetadataHalf,
    Damage::Primary,
    Damage::Repairs,
    Damage::Insert,
    Damage::Delete,
    Damage::Prefix,
    Damage::Truncate,
];

struct Xorshift(u32);

impl Xorshift {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as usize % limit.max(1)
    }
}

#[derive(Clone, Copy)]
enum View {
    /// The bytes the release archive loses, as v0.5 compared layouts.
    Absolute,
    /// The same share of each archive, as the v0.3 matrix and the RAR recovery record.
    Relative,
}

impl View {
    fn label(self) -> &'static str {
        match self {
            Self::Absolute => "absoluto",
            Self::Relative => "relativo",
        }
    }
}

struct Budget {
    /// Erasure units in the data area and their size.
    units: usize,
    unit: usize,
    /// Bytes lost at the end of the archive.
    tail: usize,
}

impl Budget {
    fn new(view: View, release: &Built, built: &Built) -> Self {
        let release_tail = release.bytes.len() - release.target.primary.start;
        match view {
            View::Absolute => Self {
                units: release.target.data.len() / CAPSULE,
                unit: CAPSULE,
                tail: release_tail,
            },
            View::Relative => Self {
                units: built.target.units.len(),
                unit: built.target.unit(),
                tail: release_tail * built.bytes.len() / release.bytes.len(),
            },
        }
    }

    fn bytes(&self, permille: usize) -> usize {
        (self.units * permille).div_ceil(1000) * self.unit
    }
}

/// Damaged copies of `bytes` for one pattern and seed.
fn damaged(
    bytes: &[u8],
    target: &Target,
    damage: Damage,
    seed: u32,
    budget: &Budget,
) -> Vec<Vec<u8>> {
    let mut rng = Xorshift(seed.wrapping_mul(0x9e37_79b9) | 1);
    let erase = |ranges: &mut dyn Iterator<Item = Range<usize>>| {
        let mut copy = bytes.to_vec();
        for range in ranges {
            copy[range].fill(0);
        }
        copy
    };
    let middle = target.data.start + target.data.len() / 2;
    match damage {
        Damage::Spread(permille) => {
            let count = budget
                .bytes(permille)
                .div_ceil(target.unit())
                .min(target.units.len());
            let mut order: Vec<_> = (0..target.units.len()).collect();
            for index in 0..count {
                let pick = index + rng.below(order.len() - index);
                order.swap(index, pick);
            }
            vec![erase(
                &mut order[..count]
                    .iter()
                    .map(|&index| target.units[index].0.clone()),
            )]
        }
        Damage::Burst(permille) => {
            // The center depends only on the seed, so a seed's bursts grow around one point.
            let length = budget.bytes(permille).min(target.data.len());
            let center = target.data.start + rng.below(target.data.len());
            let start = center
                .saturating_sub(length / 2)
                .clamp(target.data.start, target.data.end - length);
            vec![erase(&mut std::iter::once(start..start + length))]
        }
        Damage::Concentrated(permille) => {
            let groups = target
                .units
                .iter()
                .map(|(_, group)| group + 1)
                .max()
                .unwrap_or(1);
            let first = seed as usize % groups;
            let mut ordered: Vec<_> = target.units.iter().collect();
            ordered.sort_by_key(|(range, group)| ((group + groups - first) % groups, range.start));
            let mut left = budget.bytes(permille);
            let mut selected = Vec::new();
            for (range, _) in ordered {
                if left == 0 {
                    break;
                }
                left = left.saturating_sub(range.len());
                selected.push(range.clone());
            }
            vec![erase(&mut selected.into_iter())]
        }
        Damage::Crossing(permille) => {
            let length = budget.bytes(permille).min(bytes.len());
            target
                .boundaries
                .iter()
                .map(|&boundary| {
                    let start = boundary
                        .saturating_sub(length / 2)
                        .min(bytes.len() - length);
                    erase(&mut std::iter::once(start..start + length))
                })
                .collect()
        }
        Damage::Tail => {
            let length = budget.tail.min(bytes.len());
            vec![erase(&mut std::iter::once(
                bytes.len() - length..bytes.len(),
            ))]
        }
        Damage::Head => vec![erase(&mut std::iter::once(0..4096.min(bytes.len())))],
        Damage::MetadataHalf => {
            let mut order: Vec<_> = (0..target.metadata.len()).collect();
            let count = order.len().div_ceil(2);
            for index in 0..count {
                let pick = index + rng.below(order.len() - index);
                order.swap(index, pick);
            }
            vec![erase(
                &mut order[..count]
                    .iter()
                    .map(|&index| target.metadata[index].clone()),
            )]
        }
        Damage::Primary => vec![erase(&mut std::iter::once(target.primary.clone()))],
        Damage::Repairs => vec![erase(&mut target.repairs.iter().cloned())],
        Damage::Insert => {
            let mut copy = bytes.to_vec();
            copy.splice(middle..middle, vec![0x68; 777]);
            vec![copy]
        }
        Damage::Delete => {
            let mut copy = bytes.to_vec();
            copy.drain(middle..middle + 433);
            vec![copy]
        }
        Damage::Prefix => vec![bytes[1139..].to_vec()],
        Damage::Truncate => vec![bytes[..bytes.len() - 1119].to_vec()],
    }
}

#[derive(Default, Serialize)]
struct Cell {
    cases: usize,
    complete: usize,
    /// Files restored across all cases, complete or not.
    files: usize,
    total_files: usize,
}

impl Cell {
    fn text(&self) -> String {
        let share = if self.total_files == 0 {
            100.0
        } else {
            self.files as f64 * 100.0 / self.total_files as f64
        };
        format!("{}/{} ({share:.0}%)", self.complete, self.cases)
    }
}

#[derive(Serialize)]
struct Summary {
    family: &'static str,
    variant: &'static str,
    input_bytes: u64,
    files: usize,
    parts: Parts,
    delta_trials: usize,
    delta_chunks: usize,
    delta_saved: usize,
    deepest_chain: u8,
    pack_p50_ms: f64,
    pack_p95_ms: f64,
    unpack_p50_ms: f64,
    unpack_p95_ms: f64,
    extract_one_p50_ms: f64,
    extract_one_p95_ms: f64,
    /// Restoring every file from a copy with 4 KiB changed at 40% of its length.
    damaged_p50_ms: f64,
    damaged_p95_ms: f64,
    /// Chunks the probe file references, and chunks decoded to extract it.
    probe_chunks: usize,
    probe_decoded: usize,
    /// Cells by view and pattern.
    matrix: BTreeMap<String, Cell>,
    /// Largest damage share each seed survives, in percent of the data area: minimum and
    /// median over the seeds.
    thresholds: BTreeMap<String, (f64, f64)>,
    release_matrix_mismatches: usize,
    repairs_detected: Option<bool>,
    matrix_seconds: f64,
}

/// Wall times of one pipeline, in milliseconds.
#[derive(Clone, Default)]
struct Times {
    pack: Vec<f64>,
    unpack: Vec<f64>,
    one: Vec<f64>,
    damaged: Vec<f64>,
}

fn timed<T>(series: &mut Vec<f64>, work: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let started = Instant::now();
    let result = work()?;
    series.push(started.elapsed().as_secs_f64() * 1000.0);
    Ok(result)
}

fn spans(series: &[f64]) -> String {
    let (p50, p95) = quantiles(series.to_vec());
    format!("{p50:.1}/{p95:.1}")
}

fn quantiles(mut values: Vec<f64>) -> (f64, f64) {
    values.sort_by(f64::total_cmp);
    if values.is_empty() {
        return (f64::NAN, f64::NAN);
    }
    (rank(&values, 0.5), rank(&values, 0.95))
}

fn env_number(name: &str, default: usize) -> usize {
    env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

struct Settings {
    runs: usize,
    seeds: u32,
    matrix: bool,
    thresholds: bool,
}

#[test]
#[ignore = "bench prototypes of the next container; run in release mode"]
fn format_prototype_against_release() -> io::Result<()> {
    let settings = Settings {
        runs: env_number("HOLO_BENCH_RUNS", 7).max(1),
        seeds: env_number("HOLO_BENCH_SEEDS", 12).max(1) as u32,
        matrix: env::var("HOLO_BENCH_MATRIX").as_deref() != Ok("0"),
        thresholds: env::var("HOLO_BENCH_THRESHOLDS").as_deref() != Ok("0"),
    };
    let selected = env::var("HOLO_BENCH_FAMILIES").ok();
    let variants = variants();
    println!(
        "runs={} seeds={} matrix={} thresholds={}",
        settings.runs, settings.seeds, settings.matrix, settings.thresholds
    );
    let samples = corpus::material()?;
    corpus::verify_manifest(&samples)?;
    let root = tempfile::tempdir()?;
    let mut summaries = Vec::new();
    for family in families(&samples) {
        if !family.selected(selected.as_deref()) {
            continue;
        }
        summaries.extend(measure_family(&family, root.path(), &variants, &settings)?);
    }
    if let Some(path) = env::var_os("HOLO_BENCH_OUT") {
        let json = serde_json::to_string_pretty(&summaries).map_err(io::Error::other)?;
        fs::write(path, json + "\n")?;
    }
    Ok(())
}

fn measure_family(
    family: &Family,
    root: &Path,
    variants: &[Variant],
    settings: &Settings,
) -> io::Result<Vec<Summary>> {
    let base = root.join(family.name);
    let input = base.join("input");
    let expected = family.write_to(&input)?;
    println!(
        "--- {}: {} files, {} B",
        family.name,
        family.files.len(),
        family.bytes()
    );
    let (probe, probe_data) = family.probe();
    let probe_hash = blake3::hash(probe_data);
    let probe_chunks = fastcdc::v2020::FastCDC::new(
        probe_data,
        crate::archive::CHUNK_MIN,
        crate::archive::CHUNK_AVG,
        crate::archive::CHUNK_MAX,
    )
    .count();
    // The release pipeline, timed the same way, and its bytes for the equivalence check.
    let mut release = Times::default();
    let mut release_bytes = Vec::new();
    let mut times = vec![Times::default(); variants.len()];
    let mut decoded = vec![0; variants.len()];
    let mut built: Vec<Option<Built>> = (0..variants.len()).map(|_| None).collect();
    let check = |output: &Path, name: &str| {
        matches_tree(output, &expected)
            .map_err(|error| io::Error::other(format!("{name}: {error}")))
    };
    for run in 0..settings.runs {
        let directory = base.join(format!("release-{run}"));
        fs::create_dir(&directory)?;
        let archive = directory.join("archive.holo");
        let options = PackOptions {
            structured: true,
            ..PackOptions::default()
        };
        timed(&mut release.pack, || {
            pack_path_with_options(&input, &archive, options)
        })?;
        let output = directory.join("unpack");
        timed(&mut release.unpack, || {
            Archive::open(fs::File::open(&archive)?)?.extract_directory(&output)
        })?;
        check(&output, "release")?;
        let one = directory.join("one.bin");
        timed(&mut release.one, || {
            Archive::open(fs::File::open(&archive)?)?.extract_file(probe, &one)
        })?;
        assert_eq!(blake3::hash(&fs::read(&one)?), probe_hash);
        let damaged = directory.join("damaged.holo");
        damage(&archive, &damaged)?;
        let output = directory.join("damaged");
        timed(&mut release.damaged, || {
            Archive::open(fs::File::open(&damaged)?)?.extract_directory(&output)
        })?;
        check(&output, "release")?;
        if run == 0 {
            release_bytes = fs::read(&archive)?;
        }
        fs::remove_dir_all(&directory)?;

        for (index, &variant) in variants.iter().enumerate() {
            let directory = base.join(format!("{}-{run}", variant.name));
            fs::create_dir(&directory)?;
            let archive = directory.join("archive.holo");
            let times = &mut times[index];
            let packed = timed(&mut times.pack, || pack(variant, &input, &archive))?;
            let output = directory.join("unpack");
            timed(&mut times.unpack, || unpack(variant, &archive, &output))?;
            check(&output, variant.name)?;
            let one = directory.join("one.bin");
            decoded[index] = timed(&mut times.one, || {
                extract_one(variant, &archive, probe, &one)
            })?;
            assert_eq!(
                blake3::hash(&fs::read(&one)?),
                probe_hash,
                "{}",
                variant.name
            );
            let damaged = directory.join("damaged.holo");
            damage(&archive, &damaged)?;
            let output = directory.join("damaged");
            timed(&mut times.damaged, || unpack(variant, &damaged, &output))?;
            check(&output, variant.name)?;
            fs::remove_dir_all(&directory)?;
            built[index].get_or_insert(packed);
        }
    }
    let built: Vec<Built> = built.into_iter().map(Option::unwrap).collect();
    assert!(
        built[0].bytes == release_bytes,
        "{}: the bench plan must reproduce the release archive",
        family.name
    );

    println!(
        "{:16} {:>11} {:>9} {:>9} {:>9} {:>8} {:>14} {:>14} {:>12} {:>14} {:>7}",
        "variant",
        "archive B",
        "payload",
        "protect",
        "meta",
        "map",
        "pack p50/p95",
        "unpack p50/95",
        "one p50/95",
        "damaged p50/95",
        "decoded"
    );
    println!(
        "{:16} {:>11} {:>9} {:>9} {:>9} {:>8} {:>14} {:>14} {:>12} {:>14} {:>7}",
        "release",
        release_bytes.len(),
        "",
        "",
        "",
        "",
        spans(&release.pack),
        spans(&release.unpack),
        spans(&release.one),
        spans(&release.damaged),
        probe_chunks
    );
    let mut summaries = Vec::new();
    for (index, (variant, built)) in variants.iter().zip(&built).enumerate() {
        let times = &times[index];
        let (pack50, pack95) = quantiles(times.pack.clone());
        let (unpack50, unpack95) = quantiles(times.unpack.clone());
        let (one50, one95) = quantiles(times.one.clone());
        let (damaged50, damaged95) = quantiles(times.damaged.clone());
        let parts = built.parts;
        println!(
            "{:16} {:>11} {:>9} {:>9} {:>9} {:>8} {:>14} {:>14} {:>12} {:>14} {:>7}",
            variant.name,
            parts.archive,
            parts.payload,
            parts.protection,
            parts.metadata,
            parts.map,
            spans(&times.pack),
            spans(&times.unpack),
            spans(&times.one),
            spans(&times.damaged),
            decoded[index]
        );
        if variant.delta.is_some() {
            println!(
                "    delta: {} trials, {} chunks, {} B saved, deepest chain {}",
                built.delta.trials, built.delta.chosen, built.delta.saved, built.delta.deepest
            );
        }
        summaries.push(Summary {
            family: family.name,
            variant: variant.name,
            input_bytes: family.bytes(),
            files: built.files,
            parts,
            delta_trials: built.delta.trials,
            delta_chunks: built.delta.chosen,
            delta_saved: built.delta.saved,
            deepest_chain: built.delta.deepest,
            pack_p50_ms: pack50,
            pack_p95_ms: pack95,
            unpack_p50_ms: unpack50,
            unpack_p95_ms: unpack95,
            extract_one_p50_ms: one50,
            extract_one_p95_ms: one95,
            damaged_p50_ms: damaged50,
            damaged_p95_ms: damaged95,
            probe_chunks,
            probe_decoded: decoded[index],
            matrix: BTreeMap::new(),
            thresholds: BTreeMap::new(),
            release_matrix_mismatches: 0,
            repairs_detected: None,
            matrix_seconds: 0.0,
        });
    }
    fs::remove_dir_all(&base)?;
    if settings.matrix {
        damage_matrix(variants, &built, &mut summaries, settings);
    }
    Ok(summaries)
}

/// Restore every case of a pattern, cross-checking the release reader on its own archive.
fn evaluate(
    variant: Variant,
    built: &Built,
    damage: Damage,
    seeds: u32,
    budget: &Budget,
    release_check: Option<&mut usize>,
) -> Cell {
    let mut cell = Cell::default();
    let mut mismatches = 0;
    let seeds = if damage.seeded() { 1..=seeds } else { 1..=1 };
    for seed in seeds {
        for bytes in damaged(&built.bytes, &built.target, damage, seed, budget) {
            let restored = restorable(variant, &bytes);
            if release_check.is_some() && restored != release_restorable(&bytes) {
                mismatches += 1;
            }
            cell.cases += 1;
            cell.complete += usize::from(restored == built.files);
            cell.files += restored;
            cell.total_files += built.files;
        }
    }
    if let Some(count) = release_check {
        *count += mismatches;
    }
    cell
}

/// A data damage pattern of a given size in thousandths.
type Pattern = fn(usize) -> Damage;

/// The largest damage, in steps of 0.5%, after which one seed's pattern still restores every
/// file, by bisection. A seed's spread, burst and concentrated damage only grow with the budget.
fn threshold(
    variant: Variant,
    built: &Built,
    pattern: Pattern,
    seed: u32,
    budget: &Budget,
) -> usize {
    let survives = |permille| {
        damaged(&built.bytes, &built.target, pattern(permille), seed, budget)
            .iter()
            .all(|bytes| restorable(variant, bytes) == built.files)
    };
    let (mut low, mut high) = (0, 1000);
    while high - low > 5 {
        let middle = (low + high) / 2 / 5 * 5;
        if survives(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

fn print_row(label: &str, cells: impl IntoIterator<Item = String>) {
    print!("{label:42}");
    for cell in cells {
        print!(" {cell:>16}");
    }
    println!();
}

fn damage_matrix(
    variants: &[Variant],
    built: &[Built],
    summaries: &mut [Summary],
    settings: &Settings,
) {
    let release = &built[0];
    let mut elapsed = vec![0.0; variants.len()];
    let mut mismatches = 0;
    print_row(
        "dano (integrais/casos, arquivos)",
        variants.iter().map(|variant| variant.name.to_owned()),
    );
    let sections: [(&str, View, &[Damage]); 3] = [
        ("orçamento absoluto", View::Absolute, &SCALED),
        ("orçamento relativo", View::Relative, &SCALED),
        ("padrões fixos", View::Absolute, &FIXED),
    ];
    for (title, view, damages) in sections {
        println!("  {title}");
        for &damage in damages {
            let mut cells = Vec::new();
            for (index, (&variant, built)) in variants.iter().zip(built).enumerate() {
                let budget = Budget::new(view, release, built);
                let timer = Instant::now();
                let check = (index == 0).then_some(&mut mismatches);
                let cell = evaluate(variant, built, damage, settings.seeds, &budget, check);
                elapsed[index] += timer.elapsed().as_secs_f64();
                cells.push(cell.text());
                let key = format!("{} · {}", view.label(), damage.label());
                summaries[index].matrix.insert(key, cell);
            }
            print_row(&damage.label(), cells);
        }
    }
    let mut cells = Vec::new();
    for (index, (&variant, built)) in variants.iter().zip(built).enumerate() {
        let budget = Budget::new(View::Absolute, release, built);
        let bytes = damaged(&built.bytes, &built.target, Damage::Repairs, 1, &budget).remove(0);
        let detected = detects_damage(variant, &bytes);
        summaries[index].repairs_detected = Some(detected);
        cells.push(if detected { "sim" } else { "não" }.to_owned());
    }
    print_row("reparos perdidos detectados", cells);
    if settings.thresholds {
        println!("  limiar por semente, mínimo / mediana (% da área de dados)");
        let patterns: [(&str, Pattern); 3] = [
            ("sorteado", Damage::Spread),
            ("contíguo", Damage::Burst),
            ("concentrado", Damage::Concentrated),
        ];
        for view in [View::Absolute, View::Relative] {
            for (name, pattern) in patterns {
                let mut cells = Vec::new();
                for (index, (&variant, built)) in variants.iter().zip(built).enumerate() {
                    let budget = Budget::new(view, release, built);
                    let timer = Instant::now();
                    let mut values: Vec<_> = (1..=settings.seeds)
                        .map(|seed| threshold(variant, built, pattern, seed, &budget))
                        .collect();
                    elapsed[index] += timer.elapsed().as_secs_f64();
                    values.sort_unstable();
                    let minimum = values[0] as f64 / 10.0;
                    let median = values[(values.len() - 1) / 2] as f64 / 10.0;
                    cells.push(format!("{minimum:.1} / {median:.1}"));
                    summaries[index]
                        .thresholds
                        .insert(format!("{} · {name}", view.label()), (minimum, median));
                }
                print_row(&format!("{name}, orçamento {}", view.label()), cells);
            }
        }
    }
    for (index, summary) in summaries.iter_mut().enumerate() {
        summary.matrix_seconds = elapsed[index];
        summary.release_matrix_mismatches = if index == 0 { mismatches } else { 0 };
    }
    print_row(
        "tempo da matriz (s)",
        elapsed.iter().map(|seconds| format!("{seconds:.2}")),
    );
    if mismatches > 0 {
        println!(
            "    warning: the bench reader disagreed with the release reader in {mismatches} cases"
        );
    }
}
