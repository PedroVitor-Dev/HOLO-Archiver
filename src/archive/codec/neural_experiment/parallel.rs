use std::thread;

use super::*;

fn work_in_order<T: Sync, R: Send, F: Fn(&T) -> io::Result<R> + Sync>(
    input: &[T],
    workers: usize,
    process: F,
) -> io::Result<Vec<R>> {
    if workers <= 1 || input.len() <= 1 {
        return input.iter().map(process).collect();
    }
    thread::scope(|scope| {
        let process = &process;
        let jobs: Vec<_> = input
            .chunks(input.len().div_ceil(workers))
            .map(|shard| {
                scope.spawn(move || shard.iter().map(process).collect::<io::Result<Vec<_>>>())
            })
            .collect();
        let mut result = Vec::with_capacity(input.len());
        for job in jobs {
            result.extend(
                job.join()
                    .map_err(|_| io::Error::other("benchmark worker panicked"))??,
            );
        }
        Ok(result)
    })
}

fn encode_block(input: &[u8]) -> Vec<u8> {
    arithmetic::encode(input, BytePredictor::new(), usize::MAX).unwrap()
}

#[test]
fn independent_blocks_keep_bitstreams_and_order_with_multiple_workers() -> io::Result<()> {
    let input = correlated(11, 140_000);
    let jobs: Vec<_> = input.chunks(16 * 1024).collect();
    let serial = work_in_order(&jobs, 1, |block| Ok(encode_block(block)))?;
    let parallel = work_in_order(&jobs, 4, |block| Ok(encode_block(block)))?;
    assert_eq!(serial, parallel);
    Ok(())
}

#[test]
#[ignore = "measure independent blocks, worker count and reset cost"]
fn measure_parallel_block_profiles() -> io::Result<()> {
    let data = correlated(0xa9d6_540d, 2 * 1024 * 1024);
    println!(
        "correlated corpus {} B, {}",
        data.len(),
        blake3::hash(&data)
    );
    for (kib, workers) in [(64, 1), (64, 4), (64, 8), (32, 8), (16, 8), (8, 8)] {
        let jobs: Vec<_> = data.chunks(kib * 1024).collect();
        let reference = work_in_order(&jobs, 1, |block| Ok(encode_block(block)))?;
        let decode_jobs: Vec<_> = jobs.iter().zip(&reference).collect();
        let mut encoded_ms = Vec::new();
        let mut decoded_ms = Vec::new();
        let size = reference.iter().map(Vec::len).sum::<usize>();
        let protected = reference
            .iter()
            .map(|block| protected_len(block.len()))
            .sum::<usize>();
        for _ in 0..7 {
            let started = Instant::now();
            let encoded =
                work_in_order(&jobs, workers, |block| Ok(encode_block(black_box(block))))?;
            encoded_ms.push(started.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(encoded, reference);
            let started = Instant::now();
            let decoded = work_in_order(&decode_jobs, workers, |(expected, payload)| {
                arithmetic::decode(black_box(payload), expected.len(), BytePredictor::new())
            })?;
            decoded_ms.push(started.elapsed().as_secs_f64() * 1000.0);
            for (original, restored) in jobs.iter().zip(decoded) {
                assert_eq!(*original, restored);
            }
        }
        encoded_ms.sort_by(f64::total_cmp);
        decoded_ms.sort_by(f64::total_cmp);
        println!(
            "{kib:2} KiB / {workers} workers | payload {size} B, protected {protected} B | encode {:.2}/{:.2}ms | decode {:.2}/{:.2}ms",
            encoded_ms[3], encoded_ms[6], decoded_ms[3], decoded_ms[6]
        );
    }
    Ok(())
}

struct BiasAdjusted<'a> {
    model: &'a Lookup,
    context: Context,
    correction: [i16; PREFIX],
    error: [i32; PREFIX],
    bytes: usize,
}

impl<'a> BiasAdjusted<'a> {
    fn new(model: &'a Lookup) -> Self {
        Self {
            model,
            context: Context::fresh(),
            correction: [0; PREFIX],
            error: [0; PREFIX],
            bytes: 0,
        }
    }
}

impl Predictor for BiasAdjusted<'_> {
    fn counts(&self) -> [u16; 2] {
        let one = (self.model.one(&self.context) as i16 + self.correction[self.context.prefix])
            .clamp(1, 255) as u16;
        [256 - one, one]
    }

    fn observe(&mut self, bit: bool) {
        self.error[self.context.prefix] += 256 * i32::from(bit) - i32::from(self.counts()[1]);
        self.context.update(bit);
        if self.context.prefix == 1 {
            self.bytes += 1;
            if self.bytes == 64 {
                for (correction, error) in self.correction.iter_mut().zip(&mut self.error) {
                    *correction = (*correction + (*error / 512) as i16).clamp(-32, 32);
                    *error = 0;
                }
                self.bytes = 0;
            }
        }
    }
}

#[test]
fn bias_update_is_repeatable_and_resets_for_each_block() -> io::Result<()> {
    let cache = Lookup::compile(&train(&count_bits(&logs(10_000, 500, false))));
    let source = logs(80_000, 700, true);
    let frozen = arithmetic::encode(&source, Frozen::new(&cache), usize::MAX).unwrap();
    let encoded = arithmetic::encode(&source, BiasAdjusted::new(&cache), usize::MAX).unwrap();
    assert_ne!(encoded, frozen);
    assert_eq!(
        encoded,
        arithmetic::encode(&source, BiasAdjusted::new(&cache), usize::MAX).unwrap()
    );
    assert_eq!(
        arithmetic::decode(&encoded, source.len(), BiasAdjusted::new(&cache))?,
        source
    );
    Ok(())
}

#[test]
#[ignore = "measure experimental integer bias updates every 64 bytes"]
fn measure_neural_bias_update() -> io::Result<()> {
    let model = train(&count_bits(&logs(10_000, 5000, false)));
    let cache = Lookup::compile(&model);
    for (name, sample) in [
        ("held-out logs", logs(60_000, 2500, false)),
        ("shifted logs", logs(80_000, 2500, true)),
    ] {
        println!("--- {name}");
        let (encode, decode) = arithmetic_pair(|| Frozen::new(&cache));
        measure(
            "frozen INT8 LUT",
            &sample,
            &*encode,
            &*decode,
            model.weights().len(),
        )?;
        let (encode, decode) = arithmetic_pair(|| BiasAdjusted::new(&cache));
        measure(
            "bias each 64 bytes",
            &sample,
            &*encode,
            &*decode,
            model.weights().len(),
        )?;
    }
    Ok(())
}
