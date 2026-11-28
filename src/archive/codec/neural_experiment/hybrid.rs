use super::*;

const BLOCK: usize = 64 * 1024;

fn slot(input: &[u8], at: usize) -> usize {
    let key = u32::from_le_bytes(input[at..at + 4].try_into().unwrap());
    (key.wrapping_mul(0x9e37_79b1) >> 16) as usize
}

fn split_lz(input: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut latest = vec![usize::MAX; 1 << 16];
    let mut structure = Vec::new();
    let mut literals = Vec::new();
    let mut run = 0_u8;
    let mut index = 0;
    while index < input.len() {
        let mut length = 0;
        let mut distance = 0;
        if index + 4 <= input.len() {
            let previous = latest[slot(input, index)];
            if previous < index && index - previous <= u16::MAX as usize {
                distance = (index - previous) as u16;
                while length < 255
                    && index + length < input.len()
                    && input[previous + length] == input[index + length]
                {
                    length += 1;
                }
            }
        }
        let advance = if length >= 4 {
            if run > 0 {
                structure.push(run);
                run = 0;
            }
            structure.extend([0, length as u8]);
            structure.extend(distance.to_le_bytes());
            length
        } else {
            literals.push(input[index]);
            run += 1;
            if run == 127 {
                structure.push(run);
                run = 0;
            }
            1
        };
        for position in index..index + advance {
            if position + 4 <= input.len() {
                latest[slot(input, position)] = position;
            }
        }
        index += advance;
    }
    if run > 0 {
        structure.push(run);
    }
    (structure, literals)
}

fn restore_lz(structure: &[u8], literals: &[u8], size: usize) -> io::Result<Vec<u8>> {
    let malformed = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid experimental LZ streams",
        )
    };
    let mut tokens = structure;
    let mut literal_index = 0;
    let mut output = Vec::with_capacity(size);
    while let Some((&tag, rest)) = tokens.split_first() {
        tokens = rest;
        if tag == 0 {
            let &[length, lo, hi, ref tail @ ..] = tokens else {
                return Err(malformed());
            };
            tokens = tail;
            let length = usize::from(length);
            let distance = usize::from(u16::from_le_bytes([lo, hi]));
            if length < 4
                || distance == 0
                || distance > output.len()
                || output.len() + length > size
            {
                return Err(malformed());
            }
            for _ in 0..length {
                output.push(output[output.len() - distance]);
            }
        } else {
            let length = usize::from(tag);
            if output.len() + length > size {
                return Err(malformed());
            }
            let end = literal_index + length;
            output.extend_from_slice(literals.get(literal_index..end).ok_or_else(malformed)?);
            literal_index = end;
        }
    }
    if output.len() != size || literal_index != literals.len() {
        return Err(malformed());
    }
    Ok(output)
}

fn encode_hybrid(input: &[u8], model: &Lookup) -> io::Result<Vec<u8>> {
    let (structure, literals) = split_lz(input);
    let compressed_structure = zstd::bulk::compress(&structure, 1)?;
    let compressed_literals =
        arithmetic::encode(&literals, Frozen::new(model), usize::MAX).unwrap();
    let mut output = Vec::new();
    output.extend((compressed_structure.len() as u32).to_le_bytes());
    output.extend((literals.len() as u32).to_le_bytes());
    output.extend(compressed_structure);
    output.extend(compressed_literals);
    Ok(output)
}

fn decode_hybrid(payload: &[u8], size: usize, model: &Lookup) -> io::Result<Vec<u8>> {
    let malformed = || io::Error::new(io::ErrorKind::InvalidData, "invalid experimental LZ header");
    let header = payload.get(..8).ok_or_else(malformed)?;
    let structure_len = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
    let literal_len = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
    let tail = payload.get(8..).ok_or_else(malformed)?;
    if structure_len > tail.len() || literal_len > size || size > BLOCK {
        return Err(malformed());
    }
    let (structure, literals) = tail.split_at(structure_len);
    let structure = zstd::bulk::decompress(structure, 2 * size)?;
    let literals = arithmetic::decode(literals, literal_len, Frozen::new(model))?;
    restore_lz(&structure, &literals, size)
}

#[test]
fn lz_channels_restore_overlapping_matches_and_literals() -> io::Result<()> {
    for input in [Vec::new(), b"abc".repeat(200), correlated(37, BLOCK)] {
        let (structure, literals) = split_lz(&input);
        assert_eq!(restore_lz(&structure, &literals, input.len())?, input);
    }
    assert!(restore_lz(&[0, 4, 0, 0], &[], 4).is_err());
    Ok(())
}

#[test]
#[ignore = "measure lossless LZ followed by neural literal coding and sample gating"]
fn measure_lz_neural_hybrid() -> io::Result<()> {
    let training = logs(10_000, 5000, false);
    let residuals: Vec<_> = training
        .chunks(BLOCK)
        .flat_map(|chunk| split_lz(chunk).1)
        .collect();
    let log_model = train(&count_bits(&residuals));
    let logs_cache = Lookup::compile(&log_model);
    let control_training = correlated(0x68d5_7c19, 360_000);
    let control_residuals: Vec<_> = control_training
        .chunks(BLOCK)
        .flat_map(|chunk| split_lz(chunk).1)
        .collect();
    let control_model = train(&count_bits(&control_residuals));
    let control_cache = Lookup::compile(&control_model);
    for (name, sample, cache) in [
        ("held-out logs", logs(60_000, 2500, false), &logs_cache),
        ("shifted logs", logs(80_000, 2500, true), &logs_cache),
        (
            "correlated control",
            correlated(0x939a_5489, 195_000),
            &control_cache,
        ),
    ] {
        println!("--- {name}: {} B", sample.len());
        let hybrid = |data: &[u8]| encode_hybrid(data, cache);
        let baseline = |data: &[u8]| zstd::bulk::compress(data, 3);
        measure(
            "LZ + neural literals",
            &sample,
            &hybrid,
            &|data, len| decode_hybrid(data, len, cache),
            log_model.weights().len(),
        )?;
        let (adaptive, _) = arithmetic_pair(BytePredictor::new);
        probe("hybrid", &sample, &hybrid, &baseline)?;
        probe("adaptive control", &sample, &*adaptive, &baseline)?;
        let prefix = &sample[..4096];
        println!(
            "H1-H2 adjusted for shuffled-pair baseline: {:.2} bits/byte",
            adjusted_gap(prefix)
        );
    }
    Ok(())
}

fn probe(name: &str, sample: &[u8], encoder: &Encode<'_>, baseline: &Encode<'_>) -> io::Result<()> {
    let mut statistics = [0; 4];
    let mut probe_ms = 0.0;
    for block in sample.chunks(BLOCK) {
        let prefix = &block[..block.len().min(4096)];
        let start = Instant::now();
        let sampled = encoder(prefix)?.len() * 100 <= baseline(prefix)?.len() * 85;
        probe_ms += start.elapsed().as_secs_f64() * 1000.0;
        let full = protected_len(encoder(block)?.len()) < protected_len(baseline(block)?.len());
        statistics[usize::from(sampled) * 2 + usize::from(full)] += 1;
    }
    println!(
        "{name} probe 15%: TN={} FN={} FP={} TP={}, sample cost={probe_ms:.2}ms",
        statistics[0], statistics[1], statistics[2], statistics[3]
    );
    Ok(())
}

fn adjusted_gap(prefix: &[u8]) -> f64 {
    // Shuffling the target bytes preserves frequencies and estimates the finite-sample bias.
    let left = &prefix[..prefix.len() - 1];
    let right = &prefix[1..];
    let entropy = |right: &[u8]| {
        let mut pairs = vec![0_u16; 65_536];
        for (&a, &b) in left.iter().zip(right) {
            pairs[usize::from(a) * 256 + usize::from(b)] += 1;
        }
        let total = right.len() as f64;
        pairs
            .into_iter()
            .filter(|&count| count > 0)
            .map(|count| {
                let p = f64::from(count) / total;
                -p * p.log2()
            })
            .sum::<f64>()
    };
    let mut shuffled = right.to_vec();
    let mut seed = 0xc8c6_3f9d;
    for i in (1..shuffled.len()).rev() {
        let j = next(&mut seed) as usize % (i + 1);
        shuffled.swap(i, j);
    }
    entropy(&shuffled) - entropy(right)
}
