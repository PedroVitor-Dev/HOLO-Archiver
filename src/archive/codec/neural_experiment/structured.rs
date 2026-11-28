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
