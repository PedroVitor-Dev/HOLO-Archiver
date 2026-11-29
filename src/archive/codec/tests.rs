use std::time::Instant;

use super::arithmetic::{self, BytePredictor, Predictor};
use super::*;

fn sample(size: usize) -> Vec<u8> {
    let mut state = 0x1b56_c4e9_u32;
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
fn arithmetic_vectors_and_truncation() -> io::Result<()> {
    for (input, expected) in [
        (b"".as_slice(), &[2, 0, 0, 0, 0x40][..]),
        (b"A".as_slice(), &[10, 0, 0, 0, 0x41, 0x40][..]),
    ] {
        let encoded = arithmetic::encode(input, BytePredictor::new(), usize::MAX).unwrap();
        assert_eq!(encoded, expected);
        assert_eq!(
            arithmetic::decode(expected, input.len(), BytePredictor::new())?,
            input
        );
    }
    let random = sample(64 * 1024);
    for input in [random, b"HOLO Archiver".repeat(4096), vec![0; 64 * 1024]] {
        let encoded = arithmetic::encode(&input, BytePredictor::new(), usize::MAX).unwrap();
        assert_eq!(
            arithmetic::decode(&encoded, input.len(), BytePredictor::new())?,
            input
        );
        assert!(
            arithmetic::decode(
                &encoded[..encoded.len() - 1],
                input.len(),
                BytePredictor::new()
            )
            .is_err()
        );
        assert!(arithmetic::encode(&input, BytePredictor::new(), encoded.len()).is_none());
    }
    assert!(arithmetic::decode(&[2, 0, 0, 0, 0x41], 0, BytePredictor::new()).is_err());
    Ok(())
}

#[test]
fn arithmetic_estimate_is_a_tight_lower_bound() {
    let correlated: Vec<u8> = {
        let mut state = 0x1b56_c4e9_u32;
        let mut byte = 0_u8;
        (0..65_536)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let value = state as u8;
                byte = match value {
                    0..106 => byte + 1,
                    106..212 => byte + 3,
                    _ => value % 28,
                } % 28;
                byte + b'A'
            })
            .collect()
    };
    let text = "Uma entrada protegida guarda símbolos fonte e de reparo. ".repeat(80);
    let mut inputs = vec![
        Vec::new(),
        b"A".to_vec(),
        b"AB".to_vec(),
        sample(100),
        sample(4096),
        sample(65_536),
        text.into_bytes(),
        correlated[..1024].to_vec(),
        correlated[..4096].to_vec(),
        correlated.clone(),
    ];
    inputs.push(inputs[6][..3000].to_vec());
    let mut estimator = arithmetic::Estimator::new();
    for input in &inputs {
        let actual = arithmetic::encode(input, BytePredictor::new(), usize::MAX)
            .unwrap()
            .len();
        let minimum = estimator.minimum_size(input).unwrap();
        assert!(minimum <= actual, "{} B: {minimum} > {actual}", input.len());
        assert!(
            actual - minimum <= 4,
            "{} B: {minimum} vs {actual}",
            input.len()
        );
        // State from the previous input must not leak into the next estimate.
        assert_eq!(
            arithmetic::Estimator::new().minimum_size(input),
            Some(minimum)
        );
    }
    // A context that halves its counts is outside the exact model.
    assert_eq!(estimator.minimum_size(&vec![b'a'; 5000]), None);
    assert!(estimator.minimum_size(&vec![b'a'; 4000]).is_some());
}

#[test]
fn router_classifies_content_and_preserves_fast_fallback() -> io::Result<()> {
    let mut encoder = BlockEncoder::new(None, 3)?;
    let random = sample(12_000);
    let mut png = random.clone();
    png[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
    assert!(packed_signature(&png));
    assert_eq!(encoder.encode("image.png", &png, true)?.0, Coding::Raw);
    assert_eq!(
        encoder.encode("firmware.bin", &random, false)?.0,
        Coding::Raw
    );
    assert_eq!(encoder.stats.packed_bypass, 1);
    assert_eq!(encoder.stats.entropy_bypass, 1);

    for (name, domain, bytes) in [
        (
            "main.rs",
            Domain::Code,
            b"fn read() { println!(\"holo\"); }\n".repeat(512),
        ),
        (
            "build.log",
            Domain::Log,
            b"2026 INFO check passed\n".repeat(512),
        ),
        (
            "table.csv",
            Domain::Tabular,
            b"id,state,size\n23,complete,407\n".repeat(512),
        ),
        (
            "essay.txt",
            Domain::Text,
            b"Archive data is protected.\n".repeat(512),
        ),
    ] {
        assert_eq!(classify(name, &bytes).0, domain);
        let (codec, payload) = encoder.encode(name, &bytes, false)?;
        assert_ne!(codec, Coding::Raw);
        assert_eq!(
            BlockDecoder::new(None, None)?.decode(codec, payload.into_owned(), bytes.len())?,
            bytes
        );
    }
    let mut compressible_container = vec![0; 15_000];
    compressible_container[..4].copy_from_slice(b"PK\x03\x04");
    assert_eq!(
        encoder
            .encode("stored.zip", &compressible_container, true)?
            .0,
        Coding::Zstd
    );
    for size in [1, 1023, 1024, 1025, 1500, 2048, 3500] {
        classify("notes.txt", &vec![b'a'; size]);
    }
    assert!(
        Codec::Id(999)
            .coding()
            .unwrap_err()
            .to_string()
            .contains("999")
    );
    Ok(())
}

#[test]
fn dictionary_package_and_cache_validate_bytes_and_identity() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let raw = root.path().join("zstd.dict");
    let path = root.path().join("sample.hdict");
    let cache = root.path().join("cache");
    let data = sample(20_000);
    std::fs::write(&raw, &data)?;
    let dictionary = Dictionary::create(&raw, &path, Domain::Binary, "CC0-1.0", "synthetic")?;
    assert_eq!(dictionary.bytes(), data);
    let cached = dictionary.import(&cache)?;
    assert_eq!(dictionary.import(&cache)?, cached);
    assert_eq!(Dictionary::open(&cached)?.digest(), dictionary.digest());
    let mut package = std::fs::read(&path)?;
    package[20] ^= 1;
    std::fs::write(&path, package)?;
    assert!(Dictionary::open(&path).is_err());

    let (codec, bytes) =
        BlockEncoder::new(Some(&dictionary), 3)?.encode("firmware.bin", &data, false)?;
    assert_eq!(codec, Coding::ZstdDictionary);
    let digest = dictionary.digest().to_hex().to_string();
    let mut decoder = BlockDecoder::new(Some(&digest), Some(&cache))?;
    assert_eq!(decoder.decode(codec, bytes.into_owned(), data.len())?, data);
    assert!(
        BlockDecoder::new(Some(&digest), None)?
            .require_dictionary()
            .unwrap_err()
            .to_string()
            .contains(&digest)
    );
    Ok(())
}

const RANS_SCALE: u32 = 1 << 12;
const RANS_MIN: u32 = 1 << 23;

fn normalize([zero, one]: [u16; 2]) -> u32 {
    (u32::from(zero) * RANS_SCALE / u32::from(zero + one)).clamp(1, RANS_SCALE - 1)
}

fn rans_encode(input: &[u8]) -> (Vec<u8>, usize) {
    let mut predictor = BytePredictor::new();
    // Store normalized p(0) for all symbols to replay the same autoregressive model backwards.
    let mut distribution = Vec::with_capacity(input.len() * 8);
    for &byte in input {
        for shift in (0..8).rev() {
            let bit = byte & (1 << shift) != 0;
            distribution.push(normalize(predictor.counts()) as u16);
            predictor.observe(bit);
        }
    }
    let model_bytes = distribution.len() * size_of::<u16>();
    let mut state = RANS_MIN;
    let mut emitted = Vec::new();
    for (index, zero) in distribution.into_iter().enumerate().rev() {
        let bit = input[index / 8] & (1 << (7 - index % 8)) != 0;
        let zero = u32::from(zero);
        let (start, frequency) = if bit {
            (zero, RANS_SCALE - zero)
        } else {
            (0, zero)
        };
        while state >= ((RANS_MIN >> 12) << 8) * frequency {
            emitted.push(state as u8);
            state >>= 8;
        }
        state = (state / frequency) * RANS_SCALE + state % frequency + start;
    }
    let mut result = state.to_le_bytes().to_vec();
    result.extend(emitted.into_iter().rev());
    (result, model_bytes)
}

fn rans_decode(input: &[u8], size: usize) -> Vec<u8> {
    let mut state = u32::from_le_bytes(input[..4].try_into().unwrap());
    let mut bytes = input[4..].iter().copied();
    let mut predictor = BytePredictor::new();
    let mut output = Vec::with_capacity(size);
    for _ in 0..size {
        let mut byte = 0;
        for _ in 0..8 {
            let zero = normalize(predictor.counts());
            let slot = state & (RANS_SCALE - 1);
            let bit = slot >= zero;
            let (start, frequency) = if bit {
                (zero, RANS_SCALE - zero)
            } else {
                (0, zero)
            };
            state = frequency * (state >> 12) + slot - start;
            while state < RANS_MIN {
                state = (state << 8) | u32::from(bytes.next().unwrap());
            }
            predictor.observe(bit);
            byte = byte << 1 | u8::from(bit);
        }
        output.push(byte);
    }
    assert_eq!(state, RANS_MIN);
    assert!(bytes.next().is_none());
    output
}

#[test]
#[ignore = "compare experimental autoregressive codecs"]
fn measure_predictor_baselines() -> io::Result<()> {
    let code = (0..1200)
        .map(|n| format!("fn sample_{n}(input: usize) -> usize {{ input * {n} + 1 }}\n"))
        .collect::<String>();
    let logs = (0..1800)
        .map(|n| {
            format!(
                "INFO run={} step={} status=ready elapsed={}ms\n",
                n / 10,
                n % 10,
                n % 59
            )
        })
        .collect::<String>();
    let tabular = (0..3500)
        .map(|n| format!("{n},{},{}\n", n % 23, n % 117))
        .collect::<String>();
    let mut byte = 0_u8;
    let correlated: Vec<_> = sample(65_536)
        .into_iter()
        .map(|value| {
            byte = if value < 106 {
                byte + 1
            } else if value < 212 {
                byte + 3
            } else {
                value % 28
            };
            byte %= 28;
            byte + b'A'
        })
        .collect();

    for (name, data) in [
        ("code", code.as_bytes()),
        ("logs", logs.as_bytes()),
        ("tabular", tabular.as_bytes()),
        ("correlated", correlated.as_slice()),
    ] {
        let data = &data[..data.len().min(65_536)];
        let zstd_start = Instant::now();
        let zstd = zstd::bulk::compress(data, 3)?;
        let zstd_time = zstd_start.elapsed();
        let arithmetic_start = Instant::now();
        let arithmetic = arithmetic::encode(data, BytePredictor::new(), usize::MAX).unwrap();
        let arithmetic_time = arithmetic_start.elapsed();
        assert_eq!(
            arithmetic::decode(&arithmetic, data.len(), BytePredictor::new())?,
            data
        );
        let rans_start = Instant::now();
        let (rans, model_bytes) = rans_encode(data);
        let rans_time = rans_start.elapsed();
        assert_eq!(rans_decode(&rans, data.len()), data);
        println!(
            "{name}: original={} | zstd={} in {zstd_time:.2?} | arithmetic={} in {arithmetic_time:.2?} | rANS={} in {rans_time:.2?} plus {model_bytes} B distributions",
            data.len(),
            zstd.len(),
            arithmetic.len(),
            rans.len(),
        );
    }
    Ok(())
}
