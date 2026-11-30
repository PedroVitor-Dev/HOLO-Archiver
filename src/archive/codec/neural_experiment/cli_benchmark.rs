//! Process-level comparison between the release CLI and RAR.
//!
//! Both archivers run as executables on the same folders, in the same order and under the same
//! timer. Each operation records wall time, peak working set and the bytes the process read and
//! wrote, then checks every restored byte. HOLO runs also report their phase timers.

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use serde::Serialize;

use super::corpus::{self, Split};
use super::io;

/// Deterministic generator for the synthetic families (SplitMix64).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }

    fn fill(&mut self, bytes: &mut [u8]) {
        for chunk in bytes.chunks_mut(8) {
            chunk.copy_from_slice(&self.next().to_le_bytes()[..chunk.len()]);
        }
    }
}

const WORDS: [&str; 40] = [
    "archive",
    "block",
    "cache",
    "delta",
    "entry",
    "frame",
    "group",
    "index",
    "journal",
    "layer",
    "manifest",
    "offset",
    "parity",
    "queue",
    "record",
    "symbol",
    "table",
    "update",
    "window",
    "worker",
    "arquivo",
    "bloco",
    "dados",
    "entrada",
    "grupo",
    "índice",
    "leitura",
    "pasta",
    "registro",
    "resgate",
    "símbolo",
    "tabela",
    "versão",
    "verificação",
    "the",
    "and",
    "with",
    "para",
    "com",
    "uma",
];
const REGIONS: [&str; 6] = [
    "br-sul", "us-west", "eu-north", "pt-lis", "jp-east", "ca-east",
];
const STATES: [&str; 5] = ["queued", "running", "ready", "retry", "completed"];

fn sentence(rng: &mut Rng, words: usize) -> String {
    let mut text = String::new();
    for index in 0..words {
        if index > 0 {
            text.push(' ');
        }
        text.push_str(rng.pick(&WORDS));
    }
    text
}

fn small_file(rng: &mut Rng, kind: usize, target: usize) -> Vec<u8> {
    use std::fmt::Write;
    let mut text = String::new();
    if kind == 2 {
        text.push_str("id,name,region,state,value,date\n");
    }
    let mut row = 0;
    while text.len() < target {
        let id = rng.below(1_000_000);
        match kind {
            0 => writeln!(
                text,
                r#"{{"id":{id},"name":"{}-{}","region":"{}","state":"{}","score":{}.{:02},"active":{},"notes":"{}"}}"#,
                rng.pick(&WORDS),
                rng.pick(&WORDS),
                rng.pick(&REGIONS),
                rng.pick(&STATES),
                rng.below(1000),
                rng.below(100),
                rng.below(2) == 1,
                sentence(rng, 6)
            ),
            1 => {
                let words = 8 + rng.below(12);
                writeln!(text, "{}.", sentence(rng, words))
            }
            2 => writeln!(
                text,
                "{id},{}-{},{},{},{},2026-{:02}-{:02}",
                rng.pick(&WORDS),
                row,
                rng.pick(&REGIONS),
                rng.pick(&STATES),
                rng.below(100_000),
                1 + rng.below(12),
                1 + rng.below(28)
            ),
            _ => writeln!(text, "## {}\n\n{}.\n", sentence(rng, 3), sentence(rng, 24)),
        }
        .unwrap();
        row += 1;
    }
    text.into_bytes()
}

fn log_lines(rng: &mut Rng, size: usize, json: bool) -> Vec<u8> {
    use std::fmt::Write;
    let mut text = String::with_capacity(size + 256);
    let mut second = 0;
    while text.len() < size {
        second += rng.below(3);
        let (hour, minute, second_of_minute) = (second / 3600 % 24, second / 60 % 60, second % 60);
        let request = rng.next() % 100_000_000;
        let spread = rng.below(2000) + 1;
        let latency = 1 + rng.below(spread);
        let status = [200, 200, 200, 201, 204, 304, 404, 500][rng.below(8)];
        if json {
            writeln!(
                text,
                r#"{{"ts":"2026-11-{:02}T{hour:02}:{minute:02}:{second_of_minute:02}Z","request":{request},"service":"{}","region":"{}","status":{status},"latency_ms":{latency},"state":"{}"}}"#,
                1 + second / 86_400 % 28,
                rng.pick(&WORDS),
                rng.pick(&REGIONS),
                rng.pick(&STATES)
            )
        } else {
            writeln!(
                text,
                "2026-11-{:02} {hour:02}:{minute:02}:{second_of_minute:02}.{:03} {} svc={} request={request} region={} status={status} latency_ms={latency}",
                1 + second / 86_400 % 28,
                rng.below(1000),
                ["INFO", "INFO", "INFO", "WARN", "ERROR"][rng.below(5)],
                rng.pick(&WORDS),
                rng.pick(&REGIONS)
            )
        }
        .unwrap();
    }
    text.into_bytes()
}

/// Edit a few lines of the previous version, as a working copy saved between revisions.
fn next_version(rng: &mut Rng, previous: &[u8]) -> Vec<u8> {
    let mut lines: Vec<Vec<u8>> = previous
        .split_inclusive(|&byte| byte == b'\n')
        .map(<[u8]>::to_vec)
        .collect();
    for _ in 0..12 {
        let line = rng.below(lines.len());
        match rng.below(3) {
            0 => {
                let comment = format!("/* revision note: {} */\n", sentence(rng, 5));
                lines.insert(line, comment.into_bytes());
            }
            1 if lines.len() > 1 => {
                lines.remove(line);
            }
            _ => {
                let text = &mut lines[line];
                if !text.is_empty() {
                    let position = rng.below(text.len());
                    if text[position].is_ascii_digit() {
                        text[position] = b'0' + rng.below(10) as u8;
                    }
                    text.splice(position..position, *b"_r");
                }
            }
        }
    }
    lines.concat()
}

/// A folder measured by the benchmarks, with its files sorted by path.
pub(super) struct Family {
    pub(super) name: &'static str,
    pub(super) files: Vec<(String, Vec<u8>)>,
}

impl Family {
    /// A file from the middle of the archive, so solid formats must decode what precedes it.
    pub(super) fn probe(&self) -> &(String, Vec<u8>) {
        &self.files[self.files.len() / 2]
    }

    pub(super) fn bytes(&self) -> u64 {
        self.files.iter().map(|(_, data)| data.len() as u64).sum()
    }

    /// Whether `HOLO_BENCH_FAMILIES` selects this family. `stage5` runs only when listed.
    pub(super) fn selected(&self, list: Option<&str>) -> bool {
        match list {
            Some(list) => list.split(',').any(|name| name == self.name),
            None => self.name != "stage5",
        }
    }

    /// Write the files under `input` and read each once, untimed, returning their digests.
    ///
    /// The first open of a new file can include an antivirus scan.
    pub(super) fn write_to(&self, input: &Path) -> io::Result<BTreeMap<String, blake3::Hash>> {
        let mut expected = BTreeMap::new();
        for (name, data) in &self.files {
            let path = input.join(native(name));
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(&path, data)?;
            expected.insert(name.clone(), blake3::hash(data));
        }
        for (name, _) in &self.files {
            fs::read(input.join(native(name)))?;
        }
        Ok(expected)
    }
}

/// The benchmark families: the mixed Stage 5 test split, synthetic folders and, on request,
/// every Stage 5 split.
pub(super) fn families(samples: &[corpus::Sample]) -> Vec<Family> {
    let mut rng = Rng(0x484f_4c4f_2026);
    let mixed = samples
        .iter()
        .filter(|sample| sample.record.split == Split::Test)
        .map(|sample| (sample.record.name.clone(), sample.data.clone()))
        .collect();

    let extensions = ["json", "txt", "csv", "md"];
    let mut small = Vec::new();
    for directory in 0..20 {
        for file in 0..100 {
            let kind = (directory + file) % 4;
            let target = 300 + rng.below(5_700);
            small.push((
                format!("d{directory:02}/note-{file:03}.{}", extensions[kind]),
                small_file(&mut rng, kind, target),
            ));
        }
    }

    let base = samples
        .iter()
        .find(|sample| sample.record.name == "sqlite/expr.c")
        .expect("Stage 5 test split includes expr.c")
        .data
        .clone();
    let mut versions = vec![("expr-v00.c".to_owned(), base)];
    for revision in 1..30 {
        let previous = &versions.last().unwrap().1;
        let data = next_version(&mut rng, previous);
        versions.push((format!("expr-v{revision:02}.c"), data));
    }

    let records = vec![
        (
            "events.jsonl".to_owned(),
            log_lines(&mut rng, 4 << 20, true),
        ),
        (
            "service.log".to_owned(),
            log_lines(&mut rng, 8 << 20, false),
        ),
    ];

    let signatures: [(&str, &[u8]); 4] = [
        ("jpg", b"\xff\xd8\xff\xe0\x00\x10JFIF\x00"),
        ("png", b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR"),
        ("mp4", b"\x00\x00\x00\x20ftypisom\x00\x00\x02\x00"),
        ("zip", b"PK\x03\x04\x14\x00\x00\x00\x08\x00"),
    ];
    let mut media = Vec::new();
    for index in 0..12 {
        let (extension, signature) = signatures[index % signatures.len()];
        let mut data = vec![0; (256 << 10) + rng.below(5 << 18)];
        rng.fill(&mut data);
        data[..signature.len()].copy_from_slice(signature);
        media.push((format!("media-{index:02}.{extension}"), data));
    }

    let mut random = vec![0; 32 << 20];
    rng.fill(&mut random);

    let mut families = vec![
        Family {
            name: "mixed",
            files: mixed,
        },
        Family {
            name: "small-files",
            files: small,
        },
        Family {
            name: "versions",
            files: versions,
        },
        Family {
            name: "records",
            files: records,
        },
        Family {
            name: "media",
            files: media,
        },
        Family {
            name: "entropy",
            files: vec![("random.bin".to_owned(), random)],
        },
        // Only when requested: every Stage 5 split, to check routing changes on the whole corpus.
        Family {
            name: "stage5",
            files: samples
                .iter()
                .map(|sample| {
                    let split = sample.record.split.name();
                    (
                        format!("{split}/{}", sample.record.name),
                        sample.data.clone(),
                    )
                })
                .collect(),
        },
    ];
    for family in &mut families {
        family.files.sort_by(|left, right| left.0.cmp(&right.0));
    }
    families
}

#[derive(Clone, Copy)]
enum Tool {
    Holo,
    Rar {
        label: &'static str,
        pack: &'static [&'static str],
        threads: &'static [&'static str],
    },
}

impl Tool {
    fn label(self) -> &'static str {
        match self {
            Self::Holo => "holo",
            Self::Rar { label, .. } => label,
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Holo => "holo",
            Self::Rar { .. } => "rar",
        }
    }
}

const TOOLS: [Tool; 4] = [
    Tool::Holo,
    Tool::Rar {
        label: "rar-m3",
        pack: &["-m3", "-s-"],
        threads: &[],
    },
    Tool::Rar {
        label: "rar-m5-solid-rr10",
        pack: &["-m5", "-s", "-rr10%"],
        threads: &[],
    },
    Tool::Rar {
        label: "rar-m5-solid-rr10-mt1",
        pack: &["-m5", "-s", "-rr10%", "-mt1"],
        threads: &["-mt1"],
    },
];

#[derive(Default)]
struct Run {
    millis: f64,
    peak: Option<u64>,
    read: Option<u64>,
    written: Option<u64>,
    phases: BTreeMap<String, f64>,
    error: Option<String>,
}

impl Run {
    fn then(mut self, next: Run) -> Run {
        self.millis += next.millis;
        self.peak = self.peak.max(next.peak);
        self.read = self.read.zip(next.read).map(|(a, b)| a + b);
        self.written = self.written.zip(next.written).map(|(a, b)| a + b);
        self.error = self.error.or(next.error);
        self
    }

    fn fail(mut self, error: impl Into<String>) -> Run {
        self.error.get_or_insert_with(|| error.into());
        self
    }
}

#[cfg(windows)]
mod counters {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    #[repr(C)]
    #[derive(Default)]
    struct MemoryCounters {
        size: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        peak_paged_pool: usize,
        paged_pool: usize,
        peak_non_paged_pool: usize,
        non_paged_pool: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }

    #[repr(C)]
    #[derive(Default)]
    struct IoCounters {
        reads: u64,
        writes: u64,
        others: u64,
        read_bytes: u64,
        written_bytes: u64,
        other_bytes: u64,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn K32GetProcessMemoryInfo(
            process: *mut c_void,
            counters: *mut MemoryCounters,
            size: u32,
        ) -> i32;
        fn GetProcessIoCounters(process: *mut c_void, counters: *mut IoCounters) -> i32;
    }

    /// Peak working set, bytes read and bytes written by a process that has exited.
    pub(super) fn sample(child: &Child) -> (Option<u64>, Option<u64>, Option<u64>) {
        let handle = child.as_raw_handle();
        let mut memory = MemoryCounters {
            size: size_of::<MemoryCounters>() as u32,
            ..MemoryCounters::default()
        };
        let mut io = IoCounters::default();
        // SAFETY: the handle stays open while `child` lives and both structs match the Win32 ABI.
        let (memory_ok, io_ok) = unsafe {
            (
                K32GetProcessMemoryInfo(handle, &mut memory, memory.size) != 0,
                GetProcessIoCounters(handle, &mut io) != 0,
            )
        };
        (
            memory_ok.then_some(memory.peak_working_set as u64),
            io_ok.then_some(io.read_bytes),
            io_ok.then_some(io.written_bytes),
        )
    }
}

#[cfg(not(windows))]
mod counters {
    pub(super) fn sample(_: &std::process::Child) -> (Option<u64>, Option<u64>, Option<u64>) {
        (None, None, None)
    }
}

fn execute(binary: &Path, args: &[OsString], directory: Option<&Path>, profile: bool) -> Run {
    let mut command = Command::new(binary);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if profile {
        command.env("HOLO_PROFILE", "1");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    if let Some(directory) = directory {
        command.current_dir(directory);
    }
    let started = Instant::now();
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Run::default().fail(error.to_string()),
    };
    let mut stderr = child.stderr.take().expect("piped stderr");
    let drain = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let status = child.wait();
    let millis = started.elapsed().as_secs_f64() * 1000.0;
    let (peak, read, written) = counters::sample(&child);
    let stderr = drain.join().unwrap_or_default();
    let mut phases = BTreeMap::new();
    let mut messages = Vec::new();
    for line in stderr.lines() {
        match line.split('\t').collect::<Vec<_>>().as_slice() {
            ["profile", phase, _, nanos] => {
                phases.insert(
                    (*phase).to_owned(),
                    nanos.parse::<f64>().unwrap_or(0.0) / 1e6,
                );
            }
            _ => messages.push(line),
        }
    }
    let error = match status {
        Ok(status) if status.success() => None,
        Ok(status) => Some(format!("{status}: {}", messages.join(" | "))),
        Err(error) => Some(error.to_string()),
    };
    Run {
        millis,
        peak,
        read,
        written,
        phases,
        error,
    }
}

pub(super) fn files_under(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut pending = vec![root.to_owned()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                pending.push(entry.path());
            } else {
                files.push(entry.path());
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Check that `root` holds exactly the expected files, byte for byte.
pub(super) fn matches_tree(
    root: &Path,
    expected: &BTreeMap<String, blake3::Hash>,
) -> Result<(), String> {
    let files = files_under(root).map_err(|error| error.to_string())?;
    if files.len() != expected.len() {
        return Err(format!(
            "restored {} of {} files",
            files.len(),
            expected.len()
        ));
    }
    for path in files {
        let relative = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let data = fs::read(&path).map_err(|error| error.to_string())?;
        if expected.get(&relative) != Some(&blake3::hash(&data)) {
            return Err(format!("{relative} differs from the source"));
        }
    }
    Ok(())
}

/// Evict a file from the Windows cache: opening it unbuffered flushes and purges its pages.
#[cfg(windows)]
fn evict(path: &Path) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_NO_BUFFERING: u32 = 0x2000_0000;
    let paths = if path.is_dir() {
        files_under(path)?
    } else {
        vec![path.to_owned()]
    };
    for path in paths {
        fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_NO_BUFFERING)
            .open(path)?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn evict(_: &Path) -> io::Result<()> {
    Err(io::Error::other("cold cache runs require Windows"))
}

fn with_separator(path: &Path) -> OsString {
    let mut text = path.as_os_str().to_owned();
    text.push(std::path::MAIN_SEPARATOR_STR);
    text
}

pub(super) fn native(entry: &str) -> String {
    entry.replace('/', std::path::MAIN_SEPARATOR_STR)
}

struct Context<'a> {
    holo: &'a Path,
    rar: Option<&'a Path>,
    profile: bool,
    cold: bool,
}

impl Context<'_> {
    fn binary(&self, tool: Tool) -> &Path {
        match tool {
            Tool::Holo => self.holo,
            Tool::Rar { .. } => self.rar.expect("RAR tools require HOLO_BENCH_RAR"),
        }
    }

    fn prepare(&self, path: &Path) -> io::Result<()> {
        if self.cold { evict(path) } else { Ok(()) }
    }

    fn pack(&self, tool: Tool, input: &Path, archive: &Path) -> io::Result<Run> {
        self.prepare(input)?;
        let (args, directory): (Vec<OsString>, _) = match tool {
            Tool::Holo => (vec!["pack".into(), input.into(), archive.into()], None),
            Tool::Rar { pack, .. } => {
                let mut args: Vec<OsString> = ["a", "-cfg-", "-idq", "-ma5", "-r"]
                    .into_iter()
                    .chain(pack.iter().copied())
                    .map(Into::into)
                    .collect();
                args.extend([archive.into(), "*".into()]);
                (args, Some(input))
            }
        };
        Ok(execute(self.binary(tool), &args, directory, self.profile))
    }

    fn unpack(
        &self,
        tool: Tool,
        archive: &Path,
        output: &Path,
        entry: Option<&str>,
    ) -> io::Result<Run> {
        self.prepare(archive)?;
        let args: Vec<OsString> = match (tool, entry) {
            (Tool::Holo, None) => vec!["unpack-dir".into(), archive.into(), output.into()],
            (Tool::Holo, Some(entry)) => {
                fs::create_dir(output)?;
                let file = output.join(native(entry));
                fs::create_dir_all(file.parent().unwrap())?;
                vec!["extract".into(), archive.into(), entry.into(), file.into()]
            }
            (Tool::Rar { threads, .. }, entry) => {
                let mut args: Vec<OsString> = ["x", "-cfg-", "-idq", "-o-"]
                    .into_iter()
                    .chain(threads.iter().copied())
                    .map(Into::into)
                    .collect();
                args.push(archive.into());
                args.extend(entry.map(|entry| native(entry).into()));
                args.push(with_separator(output));
                args
            }
        };
        Ok(execute(self.binary(tool), &args, None, self.profile))
    }

    /// Restore a damaged copy: HOLO reads through the damage, RAR repairs first.
    fn restore_damaged(&self, tool: Tool, damaged: &Path, output: &Path) -> io::Result<Run> {
        let Tool::Rar { threads, .. } = tool else {
            return self.unpack(tool, damaged, output, None);
        };
        self.prepare(damaged)?;
        let directory = damaged.parent().unwrap();
        let before: Vec<_> = files_under(directory)?;
        let args: Vec<OsString> = ["r", "-cfg-", "-idq"]
            .into_iter()
            .chain(threads.iter().copied())
            .map(Into::into)
            .chain([damaged.as_os_str().to_owned()])
            .collect();
        let repair = execute(self.binary(tool), &args, Some(directory), false);
        let fixed = files_under(directory)?.into_iter().find(|path| {
            !before.contains(path) && path.extension().is_some_and(|ext| ext == "rar")
        });
        match fixed {
            Some(fixed) => Ok(repair.then(self.unpack(tool, &fixed, output, None)?)),
            None => Ok(repair.fail("RAR repair produced no archive")),
        }
    }
}

/// Copy an archive with 4 KiB changed at 40% of its length.
pub(super) fn damage(source: &Path, destination: &Path) -> io::Result<()> {
    let mut bytes = fs::read(source)?;
    let start = bytes.len() * 2 / 5;
    let stop = (start + 4096).min(bytes.len());
    for byte in &mut bytes[start..stop] {
        *byte ^= 0x5a;
    }
    fs::write(destination, bytes)
}

#[derive(Serialize)]
struct Summary {
    family: &'static str,
    input_bytes: u64,
    files: usize,
    tool: &'static str,
    cache: &'static str,
    operation: &'static str,
    archive_bytes: u64,
    runs: usize,
    failures: usize,
    p50_ms: f64,
    p95_ms: f64,
    peak_working_set: Option<u64>,
    read_bytes_p50: Option<u64>,
    written_bytes_p50: Option<u64>,
    phases_p50_ms: BTreeMap<String, f64>,
    error: Option<String>,
}

/// Nearest-rank quantile of sorted values.
pub(super) fn rank(sorted: &[f64], quantile: f64) -> f64 {
    sorted[((sorted.len() as f64 * quantile).ceil() as usize).max(1) - 1]
}

fn median_u64(values: impl Iterator<Item = Option<u64>>) -> Option<u64> {
    let mut values: Vec<_> = values.collect::<Option<_>>()?;
    values.sort_unstable();
    values.get(values.len().div_ceil(2).max(1) - 1).copied()
}

const OPERATIONS: [&str; 4] = ["pack", "unpack", "extract-one", "damaged-unpack"];

#[test]
#[ignore = "compare the release CLI with RAR; set HOLO_BENCH_RAR to include RAR"]
fn cli_benchmark_against_rar() -> io::Result<()> {
    let holo = env::var_os("HOLO_BENCH_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("target/release/holo")
                .with_extension(env::consts::EXE_EXTENSION)
        });
    let rar = env::var_os("HOLO_BENCH_RAR").map(PathBuf::from);
    let runs: usize = env::var("HOLO_BENCH_RUNS")
        .ok()
        .and_then(|runs| runs.parse().ok())
        .unwrap_or(7);
    let selected = env::var("HOLO_BENCH_FAMILIES").ok();
    let caches: &[&str] = match env::var("HOLO_BENCH_CACHE").as_deref() {
        Ok("cold") => &["cold"],
        Ok("both") => &["hot", "cold"],
        _ => &["hot"],
    };
    let profile = env::var("HOLO_BENCH_PROFILE").as_deref() != Ok("0");
    let tools: Vec<Tool> = TOOLS
        .into_iter()
        .filter(|tool| matches!(tool, Tool::Holo) || rar.is_some())
        .filter(|tool| {
            env::var("HOLO_BENCH_TOOLS")
                .map(|list| list.split(',').any(|name| name == tool.label()))
                .unwrap_or(true)
        })
        .collect();
    // Every run packs first; the other operations read that archive.
    let operations: Vec<&str> = OPERATIONS
        .into_iter()
        .filter(|&operation| {
            operation == "pack"
                || env::var("HOLO_BENCH_OPERATIONS")
                    .map(|list| list.split(',').any(|name| name == operation))
                    .unwrap_or(true)
        })
        .collect();
    println!(
        "holo={} rar={} runs={runs} profile={profile}",
        holo.display(),
        rar.as_deref()
            .map_or("none".into(), |path| path.display().to_string())
    );

    let samples = corpus::material()?;
    corpus::verify_manifest(&samples)?;
    let root = tempfile::tempdir()?;
    let mut summaries = Vec::new();
    for family in families(&samples) {
        if !family.selected(selected.as_deref()) {
            continue;
        }
        let base = root.path().join(family.name);
        let input = base.join("input");
        let expected = family.write_to(&input)?;
        let (probe, probe_data) = family.probe();
        let probe_expected = BTreeMap::from([(probe.clone(), blake3::hash(probe_data))]);
        println!(
            "--- {}: {} files, {} B, probe {probe}",
            family.name,
            family.files.len(),
            family.bytes()
        );

        for &cache in caches {
            let context = Context {
                holo: &holo,
                rar: rar.as_deref(),
                profile,
                cold: cache == "cold",
            };
            let mut results: BTreeMap<(&str, &str), Vec<Run>> = BTreeMap::new();
            let mut sizes: BTreeMap<&str, u64> = BTreeMap::new();
            for run in 0..runs {
                for &tool in &tools {
                    let directory = base.join(format!("{}-{cache}-{run}", tool.label()));
                    fs::create_dir(&directory)?;
                    let archive = directory.join(format!("archive.{}", tool.extension()));
                    let packed = context.pack(tool, &input, &archive)?;
                    let failed = packed.error.is_some();
                    results
                        .entry((tool.label(), "pack"))
                        .or_default()
                        .push(packed);
                    if failed {
                        fs::remove_dir_all(&directory)?;
                        continue;
                    }
                    sizes.insert(tool.label(), fs::metadata(&archive)?.len());
                    for &operation in &operations[1..] {
                        let output = directory.join(operation);
                        let (run, wanted) = match operation {
                            "unpack" => (context.unpack(tool, &archive, &output, None)?, &expected),
                            "extract-one" => (
                                context.unpack(tool, &archive, &output, Some(probe))?,
                                &probe_expected,
                            ),
                            _ => {
                                let damaged =
                                    directory.join(format!("damaged.{}", tool.extension()));
                                damage(&archive, &damaged)?;
                                (context.restore_damaged(tool, &damaged, &output)?, &expected)
                            }
                        };
                        let run = match run.error {
                            Some(_) => run,
                            None => match matches_tree(&output, wanted) {
                                Ok(()) => run,
                                Err(error) => run.fail(error),
                            },
                        };
                        results
                            .entry((tool.label(), operation))
                            .or_default()
                            .push(run);
                    }
                    fs::remove_dir_all(&directory)?;
                }
            }

            println!(
                "{:22} {:15} {:>11} {:>5} {:>10} {:>10} {:>9} {:>10}",
                "tool",
                "operation",
                "archive B",
                "fail",
                "p50 ms",
                "p95 ms",
                "peak MiB",
                "read MiB"
            );
            for &tool in &tools {
                for &operation in &operations {
                    let Some(runs) = results.get(&(tool.label(), operation)) else {
                        continue;
                    };
                    let healthy: Vec<_> = runs.iter().filter(|run| run.error.is_none()).collect();
                    let failures = runs.len() - healthy.len();
                    let mut times: Vec<_> = healthy.iter().map(|run| run.millis).collect();
                    times.sort_by(f64::total_cmp);
                    let mut phases = BTreeMap::new();
                    let names: std::collections::BTreeSet<_> =
                        healthy.iter().flat_map(|run| run.phases.keys()).collect();
                    for name in names {
                        let mut values: Vec<_> = healthy
                            .iter()
                            .map(|run| run.phases.get(name).copied().unwrap_or(0.0))
                            .collect();
                        values.sort_by(f64::total_cmp);
                        phases.insert(name.clone(), rank(&values, 0.5));
                    }
                    let summary = Summary {
                        family: family.name,
                        input_bytes: family.bytes(),
                        files: family.files.len(),
                        tool: tool.label(),
                        cache,
                        operation,
                        archive_bytes: sizes.get(tool.label()).copied().unwrap_or(0),
                        runs: runs.len(),
                        failures,
                        p50_ms: if times.is_empty() {
                            f64::NAN
                        } else {
                            rank(&times, 0.5)
                        },
                        p95_ms: if times.is_empty() {
                            f64::NAN
                        } else {
                            rank(&times, 0.95)
                        },
                        peak_working_set: healthy.iter().filter_map(|run| run.peak).max(),
                        read_bytes_p50: median_u64(healthy.iter().map(|run| run.read)),
                        written_bytes_p50: median_u64(healthy.iter().map(|run| run.written)),
                        phases_p50_ms: phases,
                        error: runs.iter().find_map(|run| run.error.clone()),
                    };
                    let mib = |bytes: Option<u64>| {
                        bytes.map_or("-".into(), |bytes| {
                            format!("{:.2}", bytes as f64 / 1048576.0)
                        })
                    };
                    println!(
                        "{:22} {:15} {:>11} {:>5} {:>10.1} {:>10.1} {:>9} {:>10}",
                        summary.tool,
                        format!("{operation}/{cache}"),
                        summary.archive_bytes,
                        summary.failures,
                        summary.p50_ms,
                        summary.p95_ms,
                        mib(summary.peak_working_set),
                        mib(summary.read_bytes_p50),
                    );
                    if let Some(error) = &summary.error {
                        println!("    error: {}", error.chars().take(160).collect::<String>());
                    }
                    if !summary.phases_p50_ms.is_empty() {
                        let total = summary
                            .phases_p50_ms
                            .get("total")
                            .copied()
                            .unwrap_or(f64::NAN);
                        let mut shares: Vec<_> = summary
                            .phases_p50_ms
                            .iter()
                            .filter(|(name, _)| name.as_str() != "total")
                            .collect();
                        shares.sort_by(|left, right| right.1.total_cmp(left.1));
                        let text: Vec<_> = shares
                            .iter()
                            .take(6)
                            .map(|(name, millis)| {
                                format!("{name} {millis:.1} ms ({:.0}%)", **millis * 100.0 / total)
                            })
                            .collect();
                        println!("    phases: {}", text.join(", "));
                    }
                    summaries.push(summary);
                }
            }
        }
        fs::remove_dir_all(&base)?;
    }
    if let Some(path) = env::var_os("HOLO_BENCH_OUT") {
        let json = serde_json::to_string_pretty(&summaries).map_err(io::Error::other)?;
        fs::write(path, json + "\n")?;
    }
    Ok(())
}
