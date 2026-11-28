use std::collections::BTreeMap;
use std::fs::File;

use super::corpus::{self, Split};
use super::*;
use crate::archive::{Archive, PackOptions, pack_path_with_options};
use crate::{CAPSULE, SYMBOL};

type Item<'a> = (&'a str, &'a [u8]);

fn encode_frames(entries: &[Item<'_>], limit: usize) -> io::Result<Vec<(usize, Vec<u8>)>> {
    let mut by_kind: BTreeMap<&str, Vec<&[u8]>> = BTreeMap::new();
    for &(family, bytes) in entries {
        by_kind.entry(family).or_default().push(bytes);
    }
    let mut zstd = zstd::bulk::Compressor::new(3)?;
    zstd.window_log(24)?;
    let mut frames = Vec::new();
    let mut raw = Vec::new();
    for group in by_kind.values() {
        for &bytes in group {
            if !raw.is_empty() && raw.len() + bytes.len() > limit {
                frames.push((raw.len(), zstd.compress(&raw)?));
                raw.clear();
            }
            raw.extend_from_slice(bytes);
        }
        if !raw.is_empty() {
            frames.push((raw.len(), zstd.compress(&raw)?));
            raw.clear();
        }
    }
    Ok(frames)
}

fn evaluate(label: &str, entries: &[Item<'_>]) -> io::Result<()> {
    let raw: usize = entries.iter().map(|(_, bytes)| bytes.len()).sum();
    println!("--- {label}: {raw} B");
    for limit in [0, 4 * 1024 * 1024, 16 * 1024 * 1024] {
        let start = Instant::now();
        let frames = encode_frames(entries, limit)?;
        let pack = start.elapsed();
        let compressed: usize = frames.iter().map(|(_, frame)| frame.len()).sum();
        // Compare the reconstruction of one record in the largest independently decodable frame.
        let (_, largest) = frames
            .iter()
            .enumerate()
            .max_by_key(|(_, (size, _))| *size)
            .unwrap();
        let start = Instant::now();
        let unpacked = zstd::bulk::decompress(&largest.1, largest.0)?;
        let decode = start.elapsed();
        assert_eq!(unpacked.len(), largest.0);
        let candidate = entries
            .iter()
            .max_by_key(|(_, bytes)| bytes.len())
            .unwrap()
            .1;
        // The full verification below is done in frame order, grouping identically to the writer.
        let mut ordered = entries.to_vec();
        ordered.sort_by_key(|&(name, _)| name);
        let mut count = 0;
        for (size, encoded) in &frames {
            let restored = zstd::bulk::decompress(encoded, *size)?;
            let mut offset = 0;
            while offset < restored.len() {
                let (_, expected) = ordered[count];
                assert_eq!(&restored[offset..offset + expected.len()], expected);
                count += 1;
                offset += expected.len();
            }
        }
        assert_eq!(count, entries.len());
        println!(
            "limit={limit} frames={} zstd_payload={compressed} B | pack {:?} | largest frame to decode={} B (largest individual file={} B) in {:?}",
            frames.len(),
            pack,
            largest.0,
            candidate.len(),
            decode
        );
    }
    Ok(())
}

#[test]
#[ignore = "measure solid size and extraction cost and simulate RaptorQ symbol sizes"]
fn stage5_solid_and_geometry_benchmark() -> io::Result<()> {
    let samples = corpus::material()?;
    corpus::verify_manifest(&samples)?;
    let test: Vec<_> = samples
        .iter()
        .filter(|sample| sample.record.split == Split::Test)
        .map(|sample| (sample.record.domain, sample.data.as_slice()))
        .collect();
    evaluate("frozen test corpus", &test)?;
    let base = test
        .iter()
        .filter(|(family, _)| *family == "code")
        .max_by_key(|(_, bytes)| bytes.len())
        .unwrap()
        .1;
    let variants: Vec<_> = (0..30)
        .map(|index| {
            let mut copy = base.to_vec();
            let position = (index * 5731 + 67) % copy.len();
            copy[position] = copy[position].wrapping_add(index as u8 + 1);
            copy
        })
        .collect();
    let versions: Vec<_> = variants
        .iter()
        .map(|data| ("versions", data.as_slice()))
        .collect();
    evaluate("synthetic near-duplicate versions", &versions)?;

    let temp = tempfile::tempdir()?;
    let versions_dir = temp.path().join("versions");
    std::fs::create_dir(&versions_dir)?;
    for (index, bytes) in variants.iter().enumerate() {
        std::fs::write(versions_dir.join(format!("version-{index:02}.c")), bytes)?;
    }
    let versions_archive = temp.path().join("versions.holo");
    let stats = crate::archive::pack_path(&versions_dir, &versions_archive)?;
    let mut versions_reader = Archive::open(File::open(versions_archive)?)?;
    assert_eq!(
        versions_reader.verify()?.state(),
        crate::archive::GroupState::Intact
    );
    println!(
        "HOLO FastCDC on versions: unique {} B, payload {} B, archive {} B",
        stats.unique_bytes, stats.stored_bytes, stats.archive_bytes
    );
    let input = temp.path().join("input");
    corpus::write_split(&samples, Split::Test, &input)?;
    let output = temp.path().join("structured.holo");
    let stats = pack_path_with_options(
        &input,
        &output,
        PackOptions {
            structured: true,
            ..PackOptions::default()
        },
    )?;
    let archive = Archive::open(File::open(output)?)?;
    let layout = archive.shared.as_ref().unwrap();
    let metadata = stats.archive_bytes as usize
        - layout
            .groups
            .iter()
            .map(|group| protected_len(group.length))
            .sum::<usize>();
    println!(
        "current archive: {} B | payload: {} B | metadata: {metadata} B | groups: {}",
        stats.archive_bytes,
        stats.stored_bytes,
        layout.groups.len()
    );
    for symbol in [512, 1024, 2048, 4096, 8192] {
        let physical = layout
            .groups
            .iter()
            .map(|group| {
                let source = group.length.div_ceil(symbol);
                (source + source.div_ceil(3) + 4) * (symbol + CAPSULE - SYMBOL)
            })
            .sum::<usize>();
        println!(
            "symbol geometry simulation {symbol} B (metadata fixed): total {} B",
            metadata + physical
        );
    }
    for divisor in [3, 4, 5] {
        let physical = layout
            .groups
            .iter()
            .map(|group| {
                let source = group.length.div_ceil(SYMBOL);
                (source + source.div_ceil(divisor) + 4) * CAPSULE
            })
            .sum::<usize>();
        println!(
            "repair budget simulation ceil(source/{divisor}) + 4: total {} B",
            metadata + physical
        );
    }
    Ok(())
}
