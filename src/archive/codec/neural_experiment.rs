use std::hint::black_box;
use std::io;
use std::time::Instant;

use super::arithmetic::{self, BytePredictor, Predictor};
use crate::protected_len;

const WIDTH: usize = 8;
const PREVIOUS: usize = 257;
const PREFIX: usize = 256;
const SIGMOID: [u16; 33] = [
    128, 144, 159, 174, 187, 199, 209, 218, 225, 232, 237, 241, 244, 246, 248, 250, 251, 252, 253,
    254, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
];

struct Context {
    earlier: usize,
    previous: usize,
    prefix: usize,
}

impl Context {
    fn fresh() -> Self {
        Self {
            earlier: 256,
            previous: 256,
            prefix: 1,
        }
    }

    fn update(&mut self, bit: bool) {
        self.prefix = self.prefix * 2 + usize::from(bit);
        if self.prefix >= PREFIX {
            self.earlier = self.previous;
            self.previous = self.prefix - PREFIX;
            self.prefix = 1;
        }
    }

    fn index(&self) -> usize {
        self.previous * PREFIX + self.prefix
    }
}

trait Frequency {
    fn one(&self, context: &Context) -> u16;
}

struct Frozen<'a, F> {
    source: &'a F,
    context: Context,
}

impl<'a, F> Frozen<'a, F> {
    fn new(source: &'a F) -> Self {
        Self {
            source,
            context: Context::fresh(),
        }
    }
}

impl<F: Frequency> Predictor for Frozen<'_, F> {
    fn counts(&self) -> [u16; 2] {
        let one = self.source.one(&self.context);
        [256 - one, one]
    }

    fn observe(&mut self, bit: bool) {
        self.context.update(bit);
    }
}

struct Neural {
    hidden: [[i8; WIDTH]; PREVIOUS],
    output: [[i8; WIDTH]; PREFIX],
    bias: [i16; PREFIX],
}

impl Neural {
    fn weights(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend(self.hidden.iter().flatten().map(|&value| value as u8));
        bytes.extend(self.output.iter().flatten().map(|&value| value as u8));
        bytes.extend(self.bias.iter().flat_map(|value| value.to_le_bytes()));
        bytes
    }
}

impl Frequency for Neural {
    fn one(&self, context: &Context) -> u16 {
        let sum: i32 = self.hidden[context.previous]
            .iter()
            .zip(self.output[context.prefix])
            .map(|(&a, b)| i32::from(a) * i32::from(b))
            .sum();
        let score = sum + i32::from(self.bias[context.prefix]);
        let one = SIGMOID[((score.unsigned_abs() + 128) / 256).min(32) as usize];
        if score < 0 { 256 - one } else { one }
    }
}

struct Lookup(Vec<u8>);

impl Lookup {
    fn compile(model: &impl Frequency) -> Self {
        Self(
            (0..PREVIOUS * PREFIX)
                .map(|index| {
                    model.one(&Context {
                        earlier: 256,
                        previous: index / PREFIX,
                        prefix: index % PREFIX,
                    }) as u8
                })
                .collect(),
        )
    }

    fn from_counts(counts: &[[u32; 2]]) -> Self {
        Self(
            counts
                .iter()
                .map(|&[zero, one]| {
                    ((u64::from(one) * 256 + 128) / (u64::from(zero) + u64::from(one) + 1))
                        .clamp(1, 255) as u8
                })
                .collect(),
        )
    }
}

impl Frequency for Lookup {
    fn one(&self, context: &Context) -> u16 {
        u16::from(self.0[context.index()])
    }
}

fn count_bits(bytes: &[u8]) -> Vec<[u32; 2]> {
    let mut counts = vec![[0, 0]; PREVIOUS * PREFIX];
    let mut context = Context::fresh();
    for &byte in bytes {
        for shift in (0..8).rev() {
            let bit = byte & (1 << shift) != 0;
            counts[context.index()][usize::from(bit)] += 1;
            context.update(bit);
        }
    }
    counts
}

fn next(state: &mut u32) -> u32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

fn train(counts: &[[u32; 2]]) -> Neural {
    let mut seed = 0x2861_abe5;
    let mut initialize = || (f64::from(next(&mut seed)) / f64::from(u32::MAX) - 0.5) * 0.24;
    let mut hidden = [[0.0_f64; WIDTH]; PREVIOUS];
    let mut output = [[0.0_f64; WIDTH]; PREFIX];
    for value in hidden
        .iter_mut()
        .flatten()
        .chain(output.iter_mut().flatten())
    {
        *value = initialize();
    }
    let rows: Vec<_> = counts
        .iter()
        .enumerate()
        .filter(|(_, pair)| pair[0] + pair[1] > 0)
        .collect();
    let mut bias_counts = [[0_u64; 2]; PREFIX];
    for &(index, &[zero, one]) in &rows {
        bias_counts[index % PREFIX][0] += u64::from(zero);
        bias_counts[index % PREFIX][1] += u64::from(one);
    }
    let mut bias = bias_counts.map(|[zero, one]| {
        ((one as f64 + 1.0) / (zero as f64 + 1.0))
            .ln()
            .clamp(-7.0, 7.0)
    });
    for epoch in 0..180 {
        let alpha = if epoch < 120 { 0.075 } else { 0.025 };
        let origin = epoch * 71 % rows.len();
        for &(index, &[zero, one]) in rows[origin..].iter().chain(&rows[..origin]) {
            let previous = index / PREFIX;
            let prefix = index % PREFIX;
            let activated = hidden[previous].map(f64::tanh);
            let score = bias[prefix]
                + activated
                    .iter()
                    .zip(output[prefix])
                    .map(|(a, b)| a * b)
                    .sum::<f64>();
            let total = f64::from(zero + one);
            let target = (f64::from(one) + 0.25) / (total + 0.5);
            let prediction = 1.0 / (1.0 + (-score).exp());
            let step = alpha * (target - prediction) * (total / 80.0).sqrt().clamp(0.15, 2.0);
            bias[prefix] += step;
            for (index, activation) in activated.into_iter().enumerate() {
                let weight = output[prefix][index];
                output[prefix][index] = (weight * 0.999_96 + step * activation).clamp(-3.9, 3.9);
                hidden[previous][index] += step * weight * (1.0 - activation * activation);
            }
        }
    }
    let quantize = |value: f64| (value * 32.0).round().clamp(-127.0, 127.0) as i8;
    Neural {
        hidden: hidden.map(|row| row.map(|value| quantize(value.tanh()))),
        output: output.map(|row| row.map(quantize)),
        bias: bias.map(|value| (value * 1024.0).round().clamp(-8192.0, 8192.0) as i16),
    }
}

fn logs(first: u32, count: u32, alternate: bool) -> Vec<u8> {
    let mut bytes = String::new();
    let mut state = first ^ 0x7320_9f5b;
    for id in first..first + count {
        use std::fmt::Write;
        let jitter = next(&mut state);
        let status = ["queued", "running", "ready", "retry", "complete"][(jitter % 5) as usize];
        if alternate {
            writeln!(
                bytes,
                "job={id} etapa={status} worker={} latencia={}us host=worker-{}",
                (jitter >> 13) % 51,
                jitter % 8300,
                id % 23
            )
            .unwrap();
        } else {
            writeln!(bytes, "2026-11-28T{:02}:{:02}:{:02}Z level=INFO id={id} state={status} elapsed={}ms node=svc-{}", id % 24, id % 60, (id / 11) % 60, jitter % 550, id % 17).unwrap();
        }
    }
    bytes.into_bytes()
}

fn correlated(mut seed: u32, len: usize) -> Vec<u8> {
    let mut previous = 0_u8;
    (0..len)
        .map(|_| {
            let random = next(&mut seed) as u8;
            previous = if random < 106 {
                previous + 1
            } else if random < 212 {
                previous + 3
            } else {
                random % 28
            };
            previous %= 28;
            previous + b'A'
        })
        .collect()
}

#[test]
fn quantized_prediction_and_lookup_generate_the_same_bitstream() -> io::Result<()> {
    let model = train(&count_bits(&correlated(41, 24_000)));
    let cached = Lookup::compile(&model);
    assert_eq!(model.weights().len(), 4616);
    for previous in 0..PREVIOUS {
        for prefix in 1..PREFIX {
            let context = Context {
                earlier: 256,
                previous,
                prefix,
            };
            assert_eq!(model.one(&context), cached.one(&context));
        }
    }
    let sample = correlated(89, 8000);
    let direct = arithmetic::encode(&sample, Frozen::new(&model), usize::MAX).unwrap();
    let lookup = arithmetic::encode(&sample, Frozen::new(&cached), usize::MAX).unwrap();
    assert_eq!(direct, lookup);
    assert_eq!(
        arithmetic::decode(&direct, sample.len(), Frozen::new(&cached))?,
        sample
    );
    Ok(())
}

type Encode<'a> = dyn Fn(&[u8]) -> io::Result<Vec<u8>> + 'a;
type Decode<'a> = dyn Fn(&[u8], usize) -> io::Result<Vec<u8>> + 'a;

type CodecPair<'a> = (Box<Encode<'a>>, Box<Decode<'a>>);

fn arithmetic_pair<'a, P: Predictor + 'a, F: Fn() -> P + Copy + 'a>(fresh: F) -> CodecPair<'a> {
    (
        Box::new(move |input| Ok(arithmetic::encode(input, fresh(), usize::MAX).unwrap())),
        Box::new(move |payload, len| arithmetic::decode(payload, len, fresh())),
    )
}

fn measure(
    name: &str,
    data: &[u8],
    encode: &Encode<'_>,
    decode: &Decode<'_>,
    weights: usize,
) -> io::Result<()> {
    let samples: Vec<_> = data.chunks(64 * 1024).collect();
    let packed: Vec<_> = samples
        .iter()
        .map(|block| encode(block))
        .collect::<io::Result<_>>()?;
    let mut encode_ms = Vec::new();
    let mut decode_ms = Vec::new();
    for _ in 0..11 {
        let start = Instant::now();
        for block in &samples {
            black_box(encode(black_box(block))?);
        }
        encode_ms.push(start.elapsed().as_secs_f64() * 1000.0);
        let start = Instant::now();
        for (bytes, block) in packed.iter().zip(&samples) {
            let restored = decode(black_box(bytes), block.len())?;
            assert_eq!(restored, *block);
            black_box(restored);
        }
        decode_ms.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    encode_ms.sort_by(f64::total_cmp);
    decode_ms.sort_by(f64::total_cmp);
    let payload = packed.iter().map(Vec::len).sum::<usize>();
    let protected = packed
        .iter()
        .map(|block| protected_len(block.len()))
        .sum::<usize>();
    let mut shared = 0;
    let mut group = 0;
    for length in packed.iter().map(Vec::len) {
        if group + length > crate::MAX_INPUT {
            shared += protected_len(group);
            group = 0;
        }
        group += length;
    }
    if group > 0 {
        shared += protected_len(group);
    }
    println!(
        "{name:20} payload={payload:6} protected={protected:6} shared={shared:6} + weights={weights:5} | encode {:.2}/{:.2}ms | decode {:.2}/{:.2}ms",
        encode_ms[5], encode_ms[10], decode_ms[5], decode_ms[10]
    );
    Ok(())
}

fn probe_zstd(input: &[u8]) -> io::Result<Vec<u8>> {
    let fast = zstd::bulk::compress(input, 3)?;
    if input.len() < 16 * 1024 || protected_len(fast.len()) == protected_len(1) {
        return Ok(fast);
    }
    let prefix = &input[..8 * 1024];
    let base = zstd::bulk::compress(prefix, 3)?;
    let candidate = zstd::bulk::compress(prefix, 6)?;
    if candidate.len() * 100 > base.len() * 95 {
        return Ok(fast);
    }
    let candidate = zstd::bulk::compress(input, 6)?;
    if protected_len(candidate.len()) < protected_len(fast.len()) {
        Ok(candidate)
    } else {
        Ok(fast)
    }
}

#[test]
#[ignore = "train the byte model and measure the release build"]
fn measure_own_neural_model() -> io::Result<()> {
    let training_logs = logs(10_000, 5000, false);
    let validation = logs(60_000, 2500, false);
    let shifted = logs(80_000, 2500, true);
    let training_control = correlated(0x68d5_7c19, 360_000);
    let control = correlated(0x939a_5489, 195_000);
    let started = Instant::now();
    let log_counts = count_bits(&training_logs);
    let log_model = train(&log_counts);
    let log_training_ms = started.elapsed().as_secs_f64() * 1000.0;
    let started = Instant::now();
    let control_counts = count_bits(&training_control);
    let control_model = train(&control_counts);
    let control_training_ms = started.elapsed().as_secs_f64() * 1000.0;
    let started = Instant::now();
    let log_cache = Lookup::compile(&log_model);
    let cache_ms = started.elapsed().as_secs_f64() * 1000.0;
    let control_cache = Lookup::compile(&control_model);
    let log_static = Lookup::from_counts(&log_counts);
    let control_static = Lookup::from_counts(&control_counts);
    println!(
        "training logs={} B/{log_training_ms:.2}ms ({}) control={} B/{control_training_ms:.2}ms ({}); cache={} B/{cache_ms:.2}ms",
        training_logs.len(),
        blake3::hash(&log_model.weights()),
        training_control.len(),
        blake3::hash(&control_model.weights()),
        log_cache.0.len()
    );
    for (name, data, model, cache, baseline) in [
        (
            "held-out logs",
            validation.as_slice(),
            &log_model,
            &log_cache,
            &log_static,
        ),
        (
            "shifted logs",
            shifted.as_slice(),
            &log_model,
            &log_cache,
            &log_static,
        ),
        (
            "repo Rust out-of-domain",
            include_bytes!("../../main.rs").as_slice(),
            &log_model,
            &log_cache,
            &log_static,
        ),
        (
            "correlated control",
            control.as_slice(),
            &control_model,
            &control_cache,
            &control_static,
        ),
    ] {
        println!("--- {name}: {} B [{}]", data.len(), blake3::hash(data));
        for level in [3, 6, 9, 19] {
            measure(
                &format!("Zstd {level}"),
                data,
                &|input| zstd::bulk::compress(input, level),
                &zstd::bulk::decompress,
                0,
            )?;
        }
        measure(
            "Zstd 3->6 probe",
            data,
            &probe_zstd,
            &zstd::bulk::decompress,
            0,
        )?;
        let (encode, decode) = arithmetic_pair(BytePredictor::new);
        measure("adaptive order 1", data, &*encode, &*decode, 0)?;
        let (encode, decode) = arithmetic_pair(|| Frozen::new(baseline));
        measure("trained counts", data, &*encode, &*decode, baseline.0.len())?;
        let weights = model.weights().len();
        let (encode, decode) = arithmetic_pair(|| Frozen::new(model));
        measure("int8 dot product", data, &*encode, &*decode, weights)?;
        let (encode, decode) = arithmetic_pair(|| Frozen::new(cache));
        measure("int8 cached", data, &*encode, &*decode, weights)?;
    }
    Ok(())
}

#[test]
#[ignore = "measure complete archives against a locally installed RAR CLI"]
fn measure_archive_tools() -> io::Result<()> {
    use std::fs::{self, File};
    use std::path::Path;
    use std::process::Command;

    use crate::archive::Archive;
    use crate::archive::writer::pack_v04 as pack_path;

    let rar = std::env::var_os("HOLO_BENCH_RAR").ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "set HOLO_BENCH_RAR to the RAR executable",
        )
    })?;
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let input = root.join("input");
    fs::create_dir(&input)?;
    let samples = [
        ("held-out.log", logs(60_000, 2500, false)),
        ("shifted.log", logs(80_000, 2500, true)),
        ("main.rs", include_bytes!("../../main.rs").to_vec()),
        ("correlated.txt", correlated(0x939a_5489, 195_000)),
    ];
    for (name, bytes) in &samples {
        fs::write(input.join(name), bytes)?;
    }
    let run_rar = |args: &[&str]| -> io::Result<()> {
        let mut command = Command::new(&rar);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let output = command.current_dir(root).args(args).output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "RAR failed for {args:?}: {} {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )));
        }
        Ok(())
    };
    let verify = |output: &Path| -> io::Result<()> {
        for (name, bytes) in &samples {
            assert_eq!(fs::read(output.join(name))?, *bytes, "{name}");
        }
        Ok(())
    };
    println!(
        "Corpus total: {} B",
        samples.iter().map(|(_, bytes)| bytes.len()).sum::<usize>()
    );
    for (profile, preset, recovery) in [
        ("HOLO v0.4", "", false),
        ("RAR 7 normal", "-m3", false),
        ("RAR 7 maximum", "-m5", false),
        ("RAR 7 maximum + rr10", "-m5", true),
    ] {
        let mut packing = Vec::new();
        let mut unpacking = Vec::new();
        let mut size = 0;
        for index in 0..7 {
            let output = format!("restored-{preset}-{recovery}-{index}");
            if preset.is_empty() {
                let archive = root.join(format!("holo-{index}.holo"));
                let start = Instant::now();
                let stats = pack_path(&input, &archive)?;
                packing.push(start.elapsed().as_secs_f64() * 1000.0);
                size = fs::metadata(&archive)?.len();
                if index == 0 {
                    let current = Archive::open(File::open(&archive)?)?;
                    let lengths: Vec<_> = current
                        .manifest
                        .chunks
                        .iter()
                        .map(|chunk| chunk.stored)
                        .collect();
                    let data_region: usize = lengths.iter().map(|&len| protected_len(len)).sum();
                    let metadata = size as usize - data_region;
                    println!(
                        "HOLO: {} unique chunks, {} B stored, {} B data frames, {metadata} B other",
                        lengths.len(),
                        stats.stored_bytes,
                        data_region
                    );
                    for limit in [64 * 1024, crate::MAX_INPUT] {
                        let mut current_group = 0;
                        let mut simulated = metadata;
                        for &length in &lengths {
                            if current_group + length > limit {
                                simulated += protected_len(current_group);
                                current_group = 0;
                            }
                            current_group += length;
                        }
                        if current_group != 0 {
                            simulated += protected_len(current_group);
                        }
                        println!(
                            "Shared protection frame <= {limit} B, size simulation: {simulated} B"
                        );
                    }
                }
                let start = Instant::now();
                Archive::open(File::open(archive)?)?.extract(&root.join(&output))?;
                unpacking.push(start.elapsed().as_secs_f64() * 1000.0);
            } else {
                let archive = format!("rar-{preset}-{recovery}-{index}.rar");
                let mut args = vec!["a", "-ma5", "-mt1", "-ep1", "-idq", preset];
                if recovery {
                    args.push("-rr10");
                }
                args.extend([&archive, "input/*"]);
                let start = Instant::now();
                run_rar(&args)?;
                packing.push(start.elapsed().as_secs_f64() * 1000.0);
                size = fs::metadata(root.join(&archive))?.len();
                let start = Instant::now();
                run_rar(&["x", "-idq", "-o-", "-mt1", &archive, &format!("{output}/")])?;
                unpacking.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            verify(&root.join(output))?;
        }
        packing.sort_by(f64::total_cmp);
        unpacking.sort_by(f64::total_cmp);
        println!(
            "{profile:22} {size:6} B | pack {:.2}/{:.2}ms | unpack {:.2}/{:.2}ms",
            packing[3], packing[6], unpacking[3], unpacking[6]
        );
    }
    Ok(())
}

mod hybrid;

mod shared;

mod profiles;

mod parallel;

mod corpus;

mod corpus_benchmark;

mod cli_benchmark;

mod format_prototype;

mod contextual;

mod exchange;

mod structured;

mod solid;
