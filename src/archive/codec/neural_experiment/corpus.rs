use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{io, next};

const SNAPSHOTS: &str = "benchmarks/stage5/v1/snapshots";
const MANIFEST: &str = include_str!("../../../../benchmarks/stage5/v1/manifest.json");
const SQLITE: &str = "sqlite/sqlite@8ed5e7365e6f12f427910188bbf6b254daad2ef6";
const HOLO: &str = "HOLO Archiver@98f3042";

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Split {
    Train,
    Validation,
    Test,
    OutOfDomain,
}

impl Split {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Train => "train",
            Self::Validation => "validation",
            Self::Test => "test",
            Self::OutOfDomain => "out-of-domain",
        }
    }
}

#[derive(Serialize)]
pub(super) struct Record {
    pub split: Split,
    pub domain: &'static str,
    pub name: String,
    source: String,
    license: &'static str,
    bytes: usize,
    blake3: String,
}

pub(super) struct Sample {
    pub record: Record,
    pub data: Vec<u8>,
}

fn snapshot_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOTS)
}

fn sample(
    split: Split,
    domain: &'static str,
    name: impl Into<String>,
    source: impl Into<String>,
    license: &'static str,
    data: Vec<u8>,
) -> Sample {
    Sample {
        record: Record {
            split,
            domain,
            name: name.into(),
            source: source.into(),
            license,
            bytes: data.len(),
            blake3: blake3::hash(&data).to_hex().to_string(),
        },
        data,
    }
}

pub(super) fn material() -> io::Result<Vec<Sample>> {
    use Split::*;
    let mut samples = Vec::new();
    for (split, domain, project, origin, license, names) in [
        (
            Train,
            "code",
            "sqlite",
            SQLITE,
            "Public domain (SQLite dedication)",
            &["where.c", "select.c"][..],
        ),
        (
            Validation,
            "code",
            "sqlite",
            SQLITE,
            "Public domain (SQLite dedication)",
            &["btree.c", "pager.c"][..],
        ),
        (
            Test,
            "code",
            "sqlite",
            SQLITE,
            "Public domain (SQLite dedication)",
            &["expr.c", "printf.c"][..],
        ),
        (
            Train,
            "code",
            "holo",
            HOLO,
            "GPL-3.0-only",
            &["manifest.rs"][..],
        ),
        (
            Validation,
            "code",
            "holo",
            HOLO,
            "GPL-3.0-only",
            &["protection.rs"][..],
        ),
        (
            Test,
            "code",
            "holo",
            HOLO,
            "GPL-3.0-only",
            &["recovery.rs", "writer.rs"][..],
        ),
        (
            Train,
            "text-pt",
            "holo",
            HOLO,
            "GPL-3.0-only",
            &["format-v0.2.md"][..],
        ),
        (
            Validation,
            "text-pt",
            "holo",
            HOLO,
            "GPL-3.0-only",
            &["format-v0.3.md"][..],
        ),
        (
            Test,
            "text-pt",
            "holo",
            HOLO,
            "GPL-3.0-only",
            &["format-v0.4.md", "format-v0.5.md"][..],
        ),
        (
            Test,
            "text-en",
            "sqlite",
            SQLITE,
            "Public domain (SQLite dedication)",
            &["README.md"][..],
        ),
    ] {
        for name in names {
            let path = format!("{project}/{name}");
            let original = if project == "sqlite" && name.ends_with(".c") {
                format!("src/{name}")
            } else if project == "holo" && name.ends_with(".rs") {
                format!("src/archive/{name}")
            } else if project == "holo" {
                format!("docs/{name}")
            } else {
                (*name).to_owned()
            };
            samples.push(sample(
                split,
                domain,
                path.clone(),
                format!("{origin}:{original}"),
                license,
                fs::read(snapshot_root().join(path))?,
            ));
        }
    }

    for (split, seed, rows) in [(Train, 1, 4_200), (Validation, 2, 1_800), (Test, 3, 3_600)] {
        for (domain, extension) in [
            ("json", "jsonl"),
            ("sql", "sql"),
            ("logs", "log"),
            ("text-en", "txt"),
            ("text-pt", "txt"),
        ] {
            samples.push(sample(
                split,
                domain,
                format!("synthetic/{domain}.{extension}"),
                format!("HOLO corpus v1 generator; seed={seed}; rows={rows}"),
                "GPL-3.0-only",
                generate(domain, seed, rows, false),
            ));
        }
    }
    for (domain, extension) in [("json", "jsonl"), ("logs", "log")] {
        samples.push(sample(
            OutOfDomain,
            domain,
            format!("shifted/{domain}.{extension}"),
            "HOLO corpus v1 generator; seed=4; rows=2400; shifted schema",
            "GPL-3.0-only",
            generate(domain, 4, 2_400, true),
        ));
    }
    let mut opaque_seed = 0x723b4f16;
    let bytes = (0..256 * 1024)
        .map(|_| next(&mut opaque_seed) as u8)
        .collect();
    samples.push(sample(
        OutOfDomain,
        "opaque",
        "shifted/random.bin",
        "HOLO corpus v1; xorshift32 seed=0x723b4f16",
        "GPL-3.0-only",
        bytes,
    ));
    Ok(samples)
}

fn generate(domain: &str, seed: u32, rows: u32, shifted: bool) -> Vec<u8> {
    use std::fmt::Write;
    let mut output = String::new();
    let mut state = seed.wrapping_mul(0x9e37_79b9);
    let regions = [
        "br-sul", "ca-east", "us-west", "eu-north", "pt-lis", "jp-east",
    ];
    let tasks = [
        "index", "commit", "recover", "verify", "copy", "compact", "flush", "scan",
    ];
    let stages = [
        "queued",
        "running",
        "ready",
        "retry",
        "completed",
        "skipped",
    ];
    let english = [
        "A background worker writes an index entry after the durable checkpoint completes.",
        "Inspect the recorded offset before attempting to recover a truncated group.",
        "The client may retry the request when a previous response is unavailable.",
        "A verification pass checked the manifest and rebuilt the damaged payload.",
        "The service queued an independent job for the next available worker.",
        "A partial write can still leave enough valid data for selective recovery.",
        "The scheduler keeps work in order while the workers process independent chunks.",
    ];
    let portuguese = [
        "O processo em segundo plano grava o índice depois de concluir o ponto de verificação.",
        "Confira o deslocamento registrado antes de tentar recuperar um grupo truncado.",
        "O cliente pode repetir a solicitação se a resposta anterior estiver indisponível.",
        "A verificação conferiu o manifesto e reconstruiu o bloco danificado.",
        "O serviço enfileirou uma tarefa independente para o próximo processo disponível.",
        "Uma gravação parcial ainda pode deixar dados íntegros para o resgate seletivo.",
        "O agendador preserva a ordem enquanto os processos tratam blocos independentes.",
    ];
    for row in 0..rows {
        let id = seed * 1_000_000 + row;
        let value = next(&mut state);
        let next_value = next(&mut state);
        let task = tasks[(value & 7) as usize];
        let status = stages[((value >> 24) % 6) as usize];
        let region = regions[(next_value % 6) as usize];
        let duration = 5 + ((value >> 7) % 2101);
        let count = next_value % 1290;
        match domain {
            "json" if shifted => writeln!(output, r#"{{"lote":{id},"evento":{{"execucao":"{task}","etapa":"{status}","latencia_us":{duration},"itens":[{count},{}]}},"datacenter":"{region}"}}"#, count / 2),
            "json" => writeln!(output, r#"{{"request_id":{id},"component":"{task}","state":"{status}","duration_ms":{duration},"region":"{region}","records":{count},"retry":{}}}"#, count.is_multiple_of(7)),
            "sql" => writeln!(output, "INSERT INTO task_event (event_id, pipeline, state, region, millis, records) VALUES ({id}, '{task}', '{status}', '{region}', {duration}, {count}) ON CONFLICT(event_id) DO UPDATE SET state=excluded.state;"),
            "logs" if shifted => writeln!(output, "lote={id} micros={duration} tarefa={task} etapa={status} itens={count} dc={region} [fila-{}]", value % 37),
            "logs" => writeln!(output, "2025-08-{:02}T{:02}:{:02}:{:02}.{:03}Z INFO svc={task} request={id} status={status} region={region} duration_ms={duration} records={count}", 1 + row/86400, row/3600, row/60%60, row%60, value%1000),
            "text-en" => writeln!(output, "Run {id} ({region}, {task}): {} Records: {count}; elapsed: {duration} ms. {}", english[value as usize % 7], english[next_value as usize % 7]),
            "text-pt" => writeln!(output, "Execução {id} ({region}, {task}): {} Registros: {count}; tempo: {duration} ms. {}", portuguese[value as usize % 7], portuguese[next_value as usize % 7]),
            _ => unreachable!(),
        }.unwrap();
    }
    output.into_bytes()
}

fn manifest(samples: &[Sample]) -> io::Result<String> {
    let records: Vec<_> = samples.iter().map(|sample| &sample.record).collect();
    let mut json = serde_json::to_string_pretty(&records).map_err(io::Error::other)?;
    json.push('\n');
    Ok(json)
}

pub(super) fn verify_manifest(samples: &[Sample]) -> io::Result<()> {
    if manifest(samples)? != MANIFEST.replace("\r\n", "\n") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Stage 5 corpus has changed; create a new revision",
        ));
    }
    Ok(())
}

pub(super) fn write_split(samples: &[Sample], split: Split, directory: &Path) -> io::Result<()> {
    fs::create_dir(directory)?;
    for sample in samples.iter().filter(|sample| sample.record.split == split) {
        let path = directory.join(&sample.record.name);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, &sample.data)?;
    }
    Ok(())
}

#[test]
fn stage5_corpus_matches_frozen_manifest_and_splits() -> io::Result<()> {
    let samples = material()?;
    verify_manifest(&samples)?;
    let mut distinct = HashSet::new();
    let mut split_sizes = BTreeMap::new();
    for sample in &samples {
        assert!(distinct.insert(&sample.record.blake3), "duplicate sample");
        *split_sizes.entry(sample.record.split.name()).or_insert(0) += sample.data.len();
    }
    assert_eq!(split_sizes.len(), 4);
    assert!(split_sizes.values().sum::<usize>() > 9_000_000);
    println!("{split_sizes:?}");
    Ok(())
}

#[test]
#[ignore = "emit the manifest for a new corpus revision"]
fn stage5_print_manifest() -> io::Result<()> {
    let samples = material()?;
    let output = std::env::var_os("HOLO_CORPUS_MANIFEST_OUT")
        .ok_or_else(|| io::Error::other("set HOLO_CORPUS_MANIFEST_OUT"))?;
    fs::write(output, manifest(&samples)?)
}
