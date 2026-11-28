use std::fs;
use std::path::PathBuf;

use super::corpus::{self, Sample, Split};
use super::*;

const CLASSES: usize = 6;
const WEIGHTS: usize = (PREVIOUS + PREFIX) * WIDTH + PREFIX * 2;
const GOLDEN_WEIGHTS: &[u8] = include_bytes!("../../../../benchmarks/stage5/v1/neural-weights.bin");
const GOLDEN_FLOW: &[u8] = include_bytes!("../../../../benchmarks/stage5/v1/neural-reference.bin");

fn restore_weights(bytes: &[u8]) -> io::Result<Neural> {
    if bytes.len() != WEIGHTS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "wrong Stage 5 model weight size",
        ));
    }
    let (hidden_bytes, tail) = bytes.split_at(PREVIOUS * WIDTH);
    let (output_bytes, bias_bytes) = tail.split_at(PREFIX * WIDTH);
    let mut hidden = [[0_i8; WIDTH]; PREVIOUS];
    let mut output = [[0_i8; WIDTH]; PREFIX];
    let mut bias = [0_i16; PREFIX];
    for (value, &raw) in hidden.iter_mut().flatten().zip(hidden_bytes) {
        *value = raw as i8;
    }
    for (value, &raw) in output.iter_mut().flatten().zip(output_bytes) {
        *value = raw as i8;
    }
    for (value, &raw) in bias.iter_mut().zip(bias_bytes.as_chunks::<2>().0) {
        *value = i16::from_le_bytes(raw);
    }
    Ok(Neural {
        hidden,
        output,
        bias,
    })
}

fn sample<'a>(samples: &'a [Sample], split: Split, domain: &str) -> &'a [u8] {
    &samples
        .iter()
        .find(|item| {
            item.record.split == split
                && item.record.domain == domain
                && (item.record.name.starts_with("synthetic/")
                    || item.record.name.starts_with("shifted/"))
        })
        .expect("stage5 benchmark domain must exist")
        .data
}

#[test]
#[ignore = "freeze actual trained model weights and reference stream"]
fn stage5_freeze_weights() -> io::Result<()> {
    let samples = corpus::material()?;
    corpus::verify_manifest(&samples)?;
    let directory = PathBuf::from(
        std::env::var_os("HOLO_STAGE5_FIXTURE_OUT")
            .ok_or_else(|| io::Error::other("set HOLO_STAGE5_FIXTURE_OUT"))?,
    );
    let model = train(&count_bits(sample(&samples, Split::Train, "logs")));
    let data = &sample(&samples, Split::Test, "logs")[..8192];
    let flow = arithmetic::encode(data, Frozen::new(&model), usize::MAX).unwrap();
    fs::write(directory.join("neural-weights.bin"), model.weights())?;
    fs::write(directory.join("neural-reference.bin"), flow)?;
    Ok(())
}

#[test]
fn stage5_frozen_integer_model_matches_reference_stream() -> io::Result<()> {
    let samples = corpus::material()?;
    let model = restore_weights(GOLDEN_WEIGHTS)?;
    let cached = Lookup::compile(&model);
    let data = &sample(&samples, Split::Test, "logs")[..8192];
    assert_eq!(model.weights(), GOLDEN_WEIGHTS);
    assert_ne!(GOLDEN_FLOW.len(), 0);
    let direct = arithmetic::encode(data, Frozen::new(&model), usize::MAX).unwrap();
    let compiled = arithmetic::encode(data, Frozen::new(&cached), usize::MAX).unwrap();
    assert_eq!(direct, GOLDEN_FLOW);
    assert_eq!(compiled, GOLDEN_FLOW);
    assert_eq!(
        arithmetic::decode(GOLDEN_FLOW, data.len(), Frozen::new(&cached))?,
        data
    );
    Ok(())
}

#[test]
#[ignore = "measure Stage 5 fixture startup and reuse in release mode"]
fn stage5_model_startup_benchmark() -> io::Result<()> {
    use std::time::Instant;

    let samples = corpus::material()?;
    corpus::verify_manifest(&samples)?;
    let original = &sample(&samples, Split::Test, "logs")[..8192];
    let weights_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("benchmarks/stage5/v1/neural-weights.bin");
    let warm = Lookup::compile(&restore_weights(GOLDEN_WEIGHTS)?);

    for mode in ["embedded-init", "external-init", "reused"] {
        let mut timings = Vec::with_capacity(101);
        for _ in 0..101 {
            let start = Instant::now();
            let initialized;
            let lookup = match mode {
                "embedded-init" => {
                    initialized = Lookup::compile(&restore_weights(GOLDEN_WEIGHTS)?);
                    &initialized
                }
                "external-init" => {
                    initialized = Lookup::compile(&restore_weights(&fs::read(&weights_path)?)?);
                    &initialized
                }
                _ => &warm,
            };
            let decoded = arithmetic::decode(GOLDEN_FLOW, original.len(), Frozen::new(lookup))?;
            timings.push(start.elapsed());
            assert_eq!(decoded, original);
        }
        timings.sort_unstable();
        println!("{mode}: p50={:?} p95={:?}", timings[50], timings[95]);
    }
    println!(
        "input={} payload={} weights={} lookup={} model_inline={}",
        original.len(),
        GOLDEN_FLOW.len(),
        GOLDEN_WEIGHTS.len(),
        warm.0.capacity(),
        std::mem::size_of::<Neural>()
    );
    Ok(())
}

fn byte_class(byte: usize) -> usize {
    match byte {
        48..=57 => 0,
        65..=90 | 97..=122 => 1,
        9 | 10 | 13 | 32 => 2,
        123 | 125 | 91 | 93 | 34 | 39 | 44 | 58 | 61 => 3,
        0..=127 => 4,
        _ => 5,
    }
}

struct Contextual {
    experts: Vec<Lookup>,
    weights: usize,
}

impl Contextual {
    fn train(input: &[u8], recurrent: bool) -> Self {
        let mut counts = vec![vec![[0_u32; 2]; PREVIOUS * PREFIX]; CLASSES];
        let mut totals = [0; CLASSES];
        let mut context = Context::fresh();
        let mut history = DecayingContext::default();
        for &byte in input {
            for shift in (0..8).rev() {
                let class = if recurrent {
                    history.bucket()
                } else {
                    byte_class(context.earlier)
                };
                let bit = byte & (1 << shift) != 0;
                counts[class][context.index()][usize::from(bit)] += 1;
                totals[class] += 1;
                Recurrent::advance(&mut context, &mut history, bit);
            }
        }
        let overall = train(&count_bits(input));
        let mut model_count = 1;
        let experts = counts
            .iter()
            .zip(totals)
            .map(|(count, total)| {
                if total >= 1_000 {
                    model_count += 1;
                    Lookup::compile(&train(count))
                } else {
                    Lookup::compile(&overall)
                }
            })
            .collect();
        Self {
            experts,
            weights: model_count * WEIGHTS,
        }
    }
}

impl Frequency for Contextual {
    fn one(&self, context: &Context) -> u16 {
        self.experts[byte_class(context.earlier)].one(context)
    }
}

// Keep a decaying count of recent structural bytes. Quantize the state to
// six buckets so the recurrent and two-byte models use the same expert budget.
#[derive(Default)]
struct DecayingContext(u16);

impl DecayingContext {
    fn observe(&mut self, byte: usize) {
        let structural = u16::from(matches!(byte_class(byte), 2 | 3));
        self.0 = (7 * self.0 + structural * 256) / 8;
    }

    fn bucket(&self) -> usize {
        usize::from(self.0) * CLASSES / 256
    }
}

struct Recurrent<'a> {
    model: &'a Contextual,
    context: Context,
    history: DecayingContext,
}

impl<'a> Recurrent<'a> {
    fn new(model: &'a Contextual) -> Self {
        Self {
            model,
            context: Context::fresh(),
            history: DecayingContext::default(),
        }
    }

    fn advance(context: &mut Context, history: &mut DecayingContext, bit: bool) {
        context.update(bit);
        if context.prefix == 1 {
            history.observe(context.previous);
        }
    }
}

impl Predictor for Recurrent<'_> {
    fn counts(&self) -> [u16; 2] {
        let one = self.model.experts[self.history.bucket()].one(&self.context);
        [256 - one, one]
    }

    fn observe(&mut self, bit: bool) {
        Self::advance(&mut self.context, &mut self.history, bit);
    }
}

struct Mixed<'a> {
    trained: Frozen<'a, Contextual>,
    adaptive: BytePredictor,
}

impl<'a> Mixed<'a> {
    fn new(model: &'a Contextual) -> Self {
        Self {
            trained: Frozen::new(model),
            adaptive: BytePredictor::new(),
        }
    }
}

impl Predictor for Mixed<'_> {
    fn counts(&self) -> [u16; 2] {
        let [zero, one] = self.adaptive.counts();
        let observations = u32::from(zero + one - 2);
        let trained = u32::from(self.trained.counts()[1]);
        let empirical = u32::from(one) * 256 / u32::from(zero + one);
        let selected =
            ((trained * 12 + empirical * observations) / (12 + observations)).clamp(1, 255) as u16;
        [256 - selected, selected]
    }

    fn observe(&mut self, bit: bool) {
        self.trained.observe(bit);
        self.adaptive.observe(bit);
    }
}

#[test]
#[ignore = "measure the contextual INT8 candidate with frozen train, validation and untouched test"]
fn stage5_contextual_model_benchmarks() -> io::Result<()> {
    let samples = corpus::material()?;
    corpus::verify_manifest(&samples)?;
    for domain in ["logs", "json"] {
        let training = sample(&samples, Split::Train, domain);
        let baseline = train(&count_bits(training));
        let cached = Lookup::compile(&baseline);
        let contextual = Contextual::train(training, false);
        let recurrent = Contextual::train(training, true);
        println!(
            "{domain}: v1 weights {WEIGHTS} B, contextual weights {} B and {} B expanded",
            contextual.weights,
            contextual.experts.len() * PREVIOUS * PREFIX
        );
        for split in [Split::Validation, Split::Test, Split::OutOfDomain] {
            let data = sample(&samples, split, domain);
            println!("--- {domain}/{}: {} B", split.name(), data.len());
            for level in [3, 19] {
                measure(
                    &format!("Zstd {level}"),
                    data,
                    &|data| zstd::bulk::compress(data, level),
                    &zstd::bulk::decompress,
                    0,
                )?;
            }
            let (encode, decode) = arithmetic_pair(BytePredictor::new);
            measure("adaptive order 1", data, &*encode, &*decode, 0)?;
            let (encode, decode) = arithmetic_pair(|| Frozen::new(&cached));
            measure("fixed INT8 v1", data, &*encode, &*decode, WEIGHTS)?;
            let (encode, decode) = arithmetic_pair(|| Frozen::new(&contextual));
            measure(
                "contextual INT8",
                data,
                &*encode,
                &*decode,
                contextual.weights,
            )?;
            let (encode, decode) = arithmetic_pair(|| Recurrent::new(&recurrent));
            measure(
                "recurrent INT8",
                data,
                &*encode,
                &*decode,
                recurrent.weights,
            )?;
            let (encode, decode) = arithmetic_pair(|| Mixed::new(&contextual));
            measure(
                "context + adaptive",
                data,
                &*encode,
                &*decode,
                contextual.weights,
            )?;
        }
    }
    Ok(())
}
