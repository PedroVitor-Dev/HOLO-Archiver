use super::corpus::{self, Split};
use super::*;
use crate::archive::codec::columnar;

#[test]
#[ignore = "compare columnar preprocessing and fallback on the Stage 5 corpus"]
fn stage5_structure_benchmark() -> io::Result<()> {
    let samples = corpus::material()?;
    corpus::verify_manifest(&samples)?;
    for item in samples.iter().filter(|item| {
        matches!(item.record.split, Split::Test | Split::OutOfDomain)
            && matches!(item.record.domain, "logs" | "json" | "sql" | "opaque")
    }) {
        let data = &item.data;
        println!(
            "--- {} / {} | {} B",
            item.record.split.name(),
            item.record.domain,
            data.len()
        );
        for level in [3, 19] {
            measure(
                &format!("Zstd {level}"),
                data,
                &|input| zstd::bulk::compress(input, level),
                &zstd::bulk::decompress,
                0,
            )?;
        }
        let chosen = |input: &[u8]| {
            let mut zstd = zstd::bulk::Compressor::new(3)?;
            let base = zstd.compress(input)?;
            let column = columnar::compress(input, &mut zstd)?
                .filter(|payload| payload.len() + 16 < base.len());
            let mut output = vec![u8::from(column.is_some())];
            output.extend(column.unwrap_or(base));
            Ok(output)
        };
        let restore = |payload: &[u8], size| {
            if payload[0] == 1 {
                columnar::decompress(&payload[1..], size)
            } else {
                zstd::bulk::decompress(&payload[1..], size)
            }
        };
        let mut supported = 0;
        let mut selected = 0;
        for input in data.chunks(64 * 1024) {
            supported += usize::from(columnar::transform(input).is_some());
            selected += usize::from(chosen(input)?[0] == 1);
        }
        println!(
            "supported/selected/total: {supported}/{selected}/{}",
            data.len().div_ceil(64 * 1024)
        );
        measure("columnar + Zstd 3", data, &chosen, &restore, 0)?;
    }
    Ok(())
}

pub(super) fn schema_fixture() -> String {
    let mut input = String::new();
    use std::fmt::Write;
    let mut state = 0x043a_714b;
    for row in 0..10_000 {
        let random = next(&mut state);
        let elapsed = if row % 11 == 0 {
            "null".to_owned()
        } else {
            (random % 1401).to_string()
        };
        let level = match row / 1200 % 3 {
            0 => "INFO",
            1 => "WARN",
            _ => "ERROR",
        };
        if row % 53 == 0 {
            writeln!(
                input,
                r#"{{"event":"rare","comment":"trânsito","event_id":{row}}}"#
            )
            .unwrap();
        } else if row % 5 == 0 {
            writeln!(input, r#"{{"event_id":{row},"level":"{level}","elapsed":{elapsed},"extras":{{"queue":{}}}}}"#, random % 43).unwrap();
        } else {
            writeln!(
                input,
                r#"{{"event_id":{row},"level":"{level}","elapsed":{elapsed}}}"#
            )
            .unwrap();
        }
    }
    input
}

#[test]
#[ignore = "benchmark schema drift within a fixed-size set of JSONL records"]
fn stage5_schema_drift_benchmark() -> io::Result<()> {
    let input = schema_fixture();
    let bytes = input.as_bytes();
    println!(
        "schema-drift fixture: {} B, {}",
        bytes.len(),
        blake3::hash(bytes)
    );
    for level in [3, 19] {
        measure(
            &format!("Zstd {level}"),
            bytes,
            &|input| zstd::bulk::compress(input, level),
            &zstd::bulk::decompress,
            0,
        )?;
    }
    let mut eligible = 0;
    let mut wins = 0;
    for block in bytes.chunks(64 * 1024) {
        let mut zstd = zstd::bulk::Compressor::new(3)?;
        let reference = zstd.compress(block)?;
        if let Some(result) = columnar::compress_drift(block, &mut zstd)? {
            eligible += 1;
            wins += usize::from(result.len() + (reference.len() / 10).max(128) <= reference.len());
        }
        assert!(columnar::compress(block, &mut zstd)?.is_none());
    }
    println!(
        "drift available {eligible}/{}, selected {wins}",
        bytes.len().div_ceil(64 * 1024)
    );
    measure(
        "columnar drift",
        bytes,
        &|block| {
            let mut zstd = zstd::bulk::Compressor::new(3)?;
            let reference = zstd.compress(block)?;
            let candidate = columnar::compress_drift(block, &mut zstd)?.filter(|candidate| {
                candidate.len() + (reference.len() / 10).max(128) <= reference.len()
            });
            let mut output = vec![u8::from(candidate.is_some())];
            output.extend(candidate.unwrap_or(reference));
            Ok(output)
        },
        &|payload, size| match payload.split_first().unwrap() {
            (1, bytes) => columnar::decompress_drift(bytes, size),
            (_, bytes) => zstd::bulk::decompress(bytes, size),
        },
        0,
    )?;
    Ok(())
}
