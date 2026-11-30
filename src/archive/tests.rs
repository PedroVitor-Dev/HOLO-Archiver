use super::codec::{Codec, Coding, LegacyCodec};
use super::writer::pack_v04 as pack_path;
use std::io::{Cursor, SeekFrom};
use std::ops::Range;

use super::manifest::{Entry, check_path};
use super::*;

struct Trace {
    bytes: Cursor<Vec<u8>>,
    reads: Vec<Range<u64>>,
}

impl Read for Trace {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let start = self.bytes.position();
        let count = self.bytes.read(output)?;
        self.reads.push(start..start + count as u64);
        Ok(count)
    }
}

impl Seek for Trace {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.bytes.seek(position)
    }
}

fn noise(len: usize) -> Vec<u8> {
    let mut state = 0x71f3_59bd_u32;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        })
        .collect()
}

#[test]
fn text_search_spans_chunks_and_respects_limits() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let input = temp.path().join("input");
    fs::create_dir(&input)?;
    let text: Vec<_> = noise(140_000)
        .into_iter()
        .map(|byte| b'A' + byte % 26)
        .collect();
    fs::write(input.join("a.txt"), &text)?;
    fs::write(input.join("b.txt"), b"ababa")?;
    fs::write(input.join("c.txt"), b"ab")?;
    fs::write(input.join("d.txt"), b"a")?;
    let output = temp.path().join("search.holo");
    super::pack_path(&input, &output)?;
    let mut archive = Archive::open(File::open(output)?)?;
    let file = find_file(&archive.manifest, "a.txt")?;
    let boundary = archive.manifest.chunks[file.chunks[0]].size;
    let query = std::str::from_utf8(&text[boundary - 8..boundary + 8]).unwrap();
    let full = archive.search_text(query, u64::MAX, 10)?;
    assert_eq!(
        full.hits,
        [TextHit {
            path: "a.txt".into(),
            offset: (boundary - 8) as u64
        }]
    );
    assert_eq!(full.scanned_bytes, text.len() as u64 + 8);
    assert!(!full.truncated);

    let limited = archive.search_text(query, (boundary + 7) as u64, 10)?;
    assert!(limited.hits.is_empty());
    assert_eq!(limited.scanned_bytes, (boundary + 7) as u64);
    assert!(limited.truncated);

    let overlaps = archive.search_text("aba", u64::MAX, 2)?;
    assert_eq!(
        overlaps.hits,
        [
            TextHit {
                path: "b.txt".into(),
                offset: 0
            },
            TextHit {
                path: "b.txt".into(),
                offset: 2
            },
        ]
    );
    assert!(!overlaps.truncated);
    let one = archive.search_text("aba", u64::MAX, 1)?;
    assert_eq!(one.hits, overlaps.hits[..1]);
    assert!(one.truncated);
    assert_eq!(
        archive.search_text("", 1, 1).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    Ok(())
}

#[test]
fn folder_round_trip_deduplicates_and_reads_only_selected_chunks() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("input");
    fs::create_dir_all(root.join("dados/vazio"))?;
    fs::write(root.join("dados/zero.txt"), [])?;
    let shared = noise(140_000);
    let small = vec![b'Z'; 10_000];
    fs::write(root.join("dados/cópia.bin"), &shared)?;
    fs::write(root.join("dados!"), &small)?;
    fs::write(root.join("repetido.bin"), &shared)?;
    let output = temp.path().join("archive.holo");
    let stats = pack_path(&root, &output)?;
    assert_eq!(stats.original_bytes, 290_000);
    assert_eq!(stats.unique_bytes, 150_000);
    assert!(stats.stored_bytes < stats.unique_bytes);
    assert_eq!(stats.archive_bytes, fs::metadata(&output)?.len());

    let mut bytes = fs::read(&output)?;
    let original = Archive::open(Cursor::new(&bytes))?;
    let stored: Vec<_> = original
        .entries()
        .filter_map(|entry| Some((entry.path, entry.stored?)))
        .collect();
    assert_eq!(
        stored.iter().map(|(_, bytes)| bytes).sum::<u64>(),
        stats.stored_bytes
    );
    assert!(stored.contains(&("repetido.bin", 0)));
    assert!(
        stored
            .iter()
            .any(|&(path, bytes)| path == "dados/cópia.bin" && bytes > 0)
    );
    assert!(original.is_folder() && !original.has_semantic_index());
    let disjoint_file = original
        .manifest
        .entries
        .iter()
        .find(|entry| entry.path == "dados!")
        .unwrap();
    let unrelated = disjoint_file.file.as_ref().unwrap().chunks[0];
    let unrelated_positions = chunk_positions(&original.manifest.chunks, unrelated, true);
    assert_eq!(
        original.manifest.chunks[unrelated].codec.coding()?,
        Coding::Zstd
    );
    assert!(original.manifest.chunks.iter().any(|chunk| {
        chunk
            .codec
            .coding()
            .is_ok_and(|coding| coding == Coding::Raw)
    }));
    let restored = temp.path().join("restored");
    Archive::open(Cursor::new(&bytes))?.extract(&restored)?;
    assert!(restored.join("dados/vazio").is_dir());
    assert!(fs::read(restored.join("dados/zero.txt"))?.is_empty());
    assert_eq!(fs::read(restored.join("dados/cópia.bin"))?, shared);
    assert_eq!(fs::read(restored.join("repetido.bin"))?, shared);
    assert_eq!(fs::read(restored.join("dados!"))?, small);
    assert_eq!(
        Archive::open(Cursor::new(&bytes))?
            .extract(&restored)
            .unwrap_err()
            .kind(),
        ErrorKind::AlreadyExists
    );

    for &offset in &unrelated_positions {
        let start = offset as usize;
        bytes[start..start + crate::CAPSULE].fill(0);
    }
    let mut archive = Archive::open(Trace {
        bytes: Cursor::new(bytes),
        reads: Vec::new(),
    })?;
    archive.source.reads.clear();
    let file = find_file(&archive.manifest, "repetido.bin")?;
    let boundary = archive.manifest.chunks[file.chunks[0]].size;
    let mut preview = [0; 32];
    assert_eq!(
        archive.read_range("repetido.bin", (boundary - 8) as u64, &mut preview)?,
        preview.len()
    );
    assert_eq!(preview, shared[boundary - 8..boundary + 24]);
    let mut cancel = 0;
    let error = archive
        .read_range_until("repetido.bin", (boundary - 8) as u64, &mut preview, || {
            cancel += 1;
            cancel == 2
        })
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Interrupted);
    assert_eq!(cancel, 2);
    assert!(archive.source.reads.iter().all(|range| {
        unrelated_positions.iter().all(|&position| {
            range.end <= position || range.start >= position + crate::CAPSULE as u64
        })
    }));
    assert_eq!(
        archive.read_range("repetido.bin", 139_996, &mut preview)?,
        4
    );
    assert_eq!(preview[..4], shared[139_996..]);
    assert_eq!(
        archive.read_range("repetido.bin", u64::MAX, &mut preview)?,
        0
    );
    assert_eq!(archive.read_range("dados/zero.txt", 0, &mut preview)?, 0);
    assert_eq!(
        archive
            .read_range("dados/vazio", 0, &mut preview)
            .unwrap_err()
            .kind(),
        ErrorKind::NotFound
    );
    assert!(
        archive
            .entries()
            .any(|entry| entry.path == "dados/vazio" && entry.size.is_none())
    );
    let selected = temp.path().join("selected.bin");
    archive.extract_file("dados/cópia.bin", &selected)?;
    assert_eq!(fs::read(&selected)?, shared);
    assert!(archive.source.reads.iter().all(|read| {
        unrelated_positions
            .iter()
            .all(|&position| read.end <= position || read.start >= position + crate::CAPSULE as u64)
    }));
    let before = fs::read_dir(temp.path())?.count();
    let failed = temp.path().join("failed");
    assert!(archive.extract(&failed).is_err());
    assert!(!failed.exists());
    assert_eq!(fs::read_dir(temp.path())?.count(), before);
    Ok(())
}

#[test]
fn manifest_and_footer_survive_capsule_overwrites() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("input");
    fs::create_dir(&root)?;
    let output = temp.path().join("archive.holo");
    pack_path(&root, &output)?;
    let mut bytes = fs::read(output)?;
    assert_eq!(bytes.len(), HEADER.len() + 2 * protected_len(FOOTER_SIZE));
    let capsule = protected_len(FOOTER_SIZE) / 6;
    let manifest = HEADER.len();
    let footer = bytes.len() - protected_len(FOOTER_SIZE);
    for offset in [manifest, footer] {
        bytes[offset..offset + capsule].fill(0);
    }
    bytes[..HEADER.len()].fill(0);
    assert_eq!(Archive::open(Cursor::new(bytes))?.entries().count(), 0);
    Ok(())
}

#[test]
fn canonical_manifest_matches_reference_and_rejects_ambiguous_paths() -> io::Result<()> {
    let manifest = Manifest {
        folder: true,
        dictionary: None,
        protection_groups: None,
        index: None,
        chunks: Vec::new(),
        entries: vec![Entry {
            path: "café".into(),
            file: None,
        }],
    };
    assert_eq!(
        serde_json::to_vec(&manifest).unwrap(),
        r#"{"folder":true,"chunks":[],"entries":[{"path":"café","file":null}]}"#.as_bytes()
    );
    for path in [
        "../file",
        "/absolute",
        "C:/name",
        r"\\host\share",
        "NUL.txt",
        "a/COM¹",
        "a//b",
        "name.",
    ] {
        assert!(check_path(path).is_err(), "{path:?}");
    }
    assert_eq!(check_path("Café")?, check_path("cafe\u{301}")?);
    for names in [["Café", "cafe\u{301}"], ["a", "a/B"]] {
        let mut entries = Vec::new();
        for name in names {
            entries.push(Entry {
                path: name.into(),
                file: Some(ArchivedFile {
                    size: 0,
                    hash: blake3::hash(&[]).to_hex().to_string(),
                    chunks: vec![],
                }),
            });
        }
        assert!(
            Manifest {
                folder: true,
                dictionary: None,
                protection_groups: None,
                index: None,
                chunks: vec![],
                entries
            }
            .validate(HEADER.len() as u64, CODEC_HEADER[5])
            .is_err()
        );
    }
    Ok(())
}

#[test]
fn refuses_output_inside_source_and_preserves_an_existing_output() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("input");
    fs::create_dir(&root)?;
    assert!(pack_path(&root, &root.join("archive.holo")).is_err());
    assert_eq!(fs::read_dir(&root)?.count(), 0);
    let output = temp.path().join("existing.holo");
    fs::write(&output, b"previous content")?;
    assert_eq!(
        pack_path(&root, &output).unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(output)?, b"previous content");
    Ok(())
}

#[test]
fn restores_manifest_across_frame_boundaries() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("input");
    fs::create_dir(&root)?;
    let output = temp.path().join("archive.holo");
    for index in 0..1200 {
        let name = format!("{index:04}-{}", "m".repeat(100));
        fs::write(root.join(name), [])?;
    }
    pack_path(&root, &output)?;
    let archive = Archive::open(File::open(output)?)?;
    assert_eq!(archive.entries().count(), 1200);
    let manifest_size = serde_json::to_vec(&archive.manifest).unwrap().len();
    assert!(manifest_size > MAX_INPUT);
    Ok(())
}

#[test]
fn reports_a_full_destination_during_decoding() -> io::Result<()> {
    struct Full;
    impl Write for Full {
        fn write(&mut self, _data: &[u8]) -> io::Result<usize> {
            Err(ErrorKind::StorageFull.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let temp = tempfile::tempdir()?;
    let file = temp.path().join("input.txt");
    fs::write(&file, b"nonempty")?;
    let output = temp.path().join("archive.holo");
    pack_path(&file, &output)?;
    let mut archive = Archive::open(File::open(output)?)?;
    let (manifest, mut reader) = archive.parts();
    let entry = manifest.entries[0].file.as_ref().unwrap();
    let result = reader.decode(entry, Full);
    assert_eq!(result.unwrap_err().kind(), ErrorKind::StorageFull);
    Ok(())
}

#[cfg(unix)]
#[test]
fn refuses_symbolic_links_in_the_source_tree() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("input");
    fs::create_dir(&root)?;
    std::os::unix::fs::symlink("missing", root.join("link"))?;
    let output = temp.path().join("archive.holo");
    assert!(pack_path(&root, &output).is_err());
    assert!(!output.exists());
    Ok(())
}

#[cfg(windows)]
#[test]
fn refuses_directory_junctions_in_the_source_tree() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("input");
    let target = temp.path().join("target");
    fs::create_dir_all(target.join("inside"))?;
    fs::create_dir(&root)?;
    fs::write(root.join("kept.txt"), b"kept")?;
    // Junctions need no special privilege, unlike symbolic links.
    let created = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(root.join("link"))
        .arg(&target)
        .output()?;
    assert!(created.status.success(), "{created:?}");
    let output = temp.path().join("archive.holo");
    let error = pack_path(&root, &output).unwrap_err();
    assert!(
        error.to_string().contains("unsupported source entry"),
        "{error}"
    );
    assert!(!output.exists());
    Ok(())
}

#[test]
#[ignore = "synthetic measurement for the format 0.2 specification"]
fn measure_chunk_profiles() {
    use fastcdc::v2020::FastCDC;
    use std::collections::HashSet;
    use std::time::Instant;

    let original = noise(8 * 1024 * 1024);
    let mut edited = original.clone();
    edited.splice(2_097_152..2_097_408, vec![b'X'; 1536]);
    for (min, avg, max) in [(2, 8, 32), (4, 16, 64), (8, 32, 128)] {
        let start = Instant::now();
        let mut unique = 0;
        let mut seen = HashSet::new();
        let mut total = 0;
        for input in [&original, &edited] {
            for chunk in FastCDC::new(input, min * 1024, avg * 1024, max * 1024) {
                total += 1;
                let contents = &input[chunk.offset..chunk.offset + chunk.length];
                if seen.insert(blake3::hash(contents)) {
                    unique += contents.len();
                }
            }
        }
        println!(
            "{min}/{avg}/{max} KiB: {total} references, {} unique chunks, {unique} unique bytes, {:?}",
            seen.len(),
            start.elapsed()
        );
    }
}

fn protection_fixture() -> io::Result<Vec<u8>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("input");
    fs::create_dir(&root)?;
    let mut contents = noise(23_000);
    for index in 0..4 {
        contents.rotate_left(4879);
        for (offset, byte) in contents.iter_mut().enumerate().step_by(219) {
            *byte ^= (offset % 255 + index) as u8;
        }
        fs::write(root.join(format!("file-{index}.bin")), &contents)?;
    }
    let archive = temp.path().join("test.holo");
    pack_path(&root, &archive)?;
    historical_fixture(&fs::read(archive)?, INTERLEAVED_HEADER)
}

#[test]
fn repairs_local_shifts_truncations_duplicates_and_reordering() -> io::Result<()> {
    use crate::CAPSULE;
    let original = protection_fixture()?;
    let archive = Archive::open(Cursor::new(&original))?;
    let first_group = chunk_positions(&archive.manifest.chunks, 0, true);
    let first = first_group[0] as usize;
    let second = first_group[1] as usize;
    let duplicate = original[first..first + CAPSULE].to_vec();
    let mut duplicated = original.clone();
    duplicated[second..second + CAPSULE].copy_from_slice(&duplicate);
    let mut reordered = original.clone();
    let other = original[second..second + CAPSULE].to_vec();
    reordered[first..first + CAPSULE].copy_from_slice(&other);
    reordered[second..second + CAPSULE].copy_from_slice(&duplicate);
    let mut inserted = original.clone();
    inserted.splice(first + 204..first + 204, vec![0x68; 777]);
    let mut removed = original.clone();
    removed.drain(second + 80..second + 513);
    let faults = [
        ("duplicate", duplicated),
        ("reorder", reordered),
        ("insertion", inserted),
        ("deletion", removed),
        ("prefix", original[CAPSULE + 37..].to_vec()),
        ("suffix", original[..original.len() - CAPSULE - 17].to_vec()),
    ];
    let temp = tempfile::tempdir()?;
    for (name, bytes) in faults {
        let mut damaged =
            Archive::open(Cursor::new(bytes)).unwrap_or_else(|error| panic!("{name}: {error}"));
        let report = damaged.verify()?;
        assert_eq!(report.state(), GroupState::Recovered, "{name}: {report:?}");
        if name == "duplicate" {
            let group = report
                .groups
                .iter()
                .find(|group| group.name == "chunk:0")
                .unwrap();
            assert_eq!(group.health.duplicates, 1);
            assert_eq!(group.health.missing(), 1);
        }
        let healed = temp.path().join(format!("{name}.holo"));
        damaged.heal(&healed)?;
        assert_eq!(fs::read(healed)?, original, "{name}");
    }
    Ok(())
}

#[test]
fn reports_a_missing_group_and_salvages_only_hash_verified_files() -> io::Result<()> {
    let original = protection_fixture()?;
    let intact = Archive::open(Cursor::new(&original))?;
    let lost = intact.manifest.entries[0].file.as_ref().unwrap().chunks[0];
    let mut bytes = original.clone();
    for offset in chunk_positions(&intact.manifest.chunks, lost, true) {
        bytes[offset as usize..offset as usize + crate::CAPSULE].fill(0);
    }
    let mut damaged = Archive::open(Cursor::new(bytes))?;
    let report = damaged.verify()?;
    assert_eq!(report.state(), GroupState::Missing);
    assert_eq!(report.files[0].missing_chunks, vec![lost]);
    let temp = tempfile::tempdir()?;
    let healed = temp.path().join("healed.holo");
    assert!(damaged.heal(&healed).is_err());
    assert!(!healed.exists());
    let output = temp.path().join("salvage");
    let recovered = damaged.salvage(&output)?;
    assert_eq!(recovered.exported, 3);
    assert_eq!(recovered.missing.len(), 1);
    assert!(!output.join(&recovered.missing[0].path).exists());
    for entry in intact.manifest.entries.iter().skip(1) {
        assert_eq!(
            blake3::hash(&fs::read(output.join(&entry.path))?)
                .to_hex()
                .as_str(),
            entry.file.as_ref().unwrap().hash,
        );
    }
    Ok(())
}

#[test]
fn sparse_byte_damage_in_each_capsule_exhausts_all_data_groups() -> io::Result<()> {
    let clean = protection_fixture()?;
    let original = Archive::open(Cursor::new(&clean))?;
    let mut bytes = clean.clone();
    let groups = original.manifest.chunks.len();
    for id in 0..groups {
        for offset in chunk_positions(&original.manifest.chunks, id, true) {
            bytes[offset as usize + 100] ^= 1;
        }
    }
    let report = Archive::open(Cursor::new(bytes))?.verify()?;
    assert_eq!(report.state(), GroupState::Missing);
    assert_eq!(
        report
            .groups
            .iter()
            .filter(|group| group.health.state == GroupState::Missing)
            .count(),
        groups,
    );
    assert!(
        report
            .files
            .iter()
            .all(|file| file.state == GroupState::Missing)
    );
    Ok(())
}

fn historical_fixture(original: &[u8], header: &[u8; 6]) -> io::Result<Vec<u8>> {
    use crate::pack;

    let mut archive = Archive::open(Cursor::new(original))?;
    let mut old = header.to_vec();
    let (manifest, mut reader) = archive.parts();
    let width = if header[5] >= 3 {
        protection::STRIPE
    } else {
        1
    };
    for start in (0..manifest.chunks.len()).step_by(width) {
        let mut frames = Vec::new();
        for id in start..(start + width).min(manifest.chunks.len()) {
            let (payload, _) = reader.recover(id)?.required("test chunk")?;
            frames.push(pack(&payload)?);
        }
        protection::write_stripe(&mut old, &frames)?;
    }
    let manifest_offset = old.len() as u64;
    for chunk in &mut archive.manifest.chunks {
        if header[5] < 3 {
            chunk.payload_hash = None;
        }
        chunk.codec = Codec::Legacy(match chunk.codec.coding()? {
            Coding::Raw => LegacyCodec::Raw,
            Coding::Zstd => LegacyCodec::Zstd,
            _ => panic!("fixture must only contain original codecs"),
        });
    }
    let canonical = serde_json::to_vec(&archive.manifest).unwrap();
    for segment in canonical.chunks(MAX_INPUT) {
        old.extend(pack(segment)?);
    }
    let mut footer = [0; FOOTER_SIZE];
    footer[..6].copy_from_slice(header);
    footer[6..14].copy_from_slice(&manifest_offset.to_le_bytes());
    footer[14..18].copy_from_slice(&(canonical.len() as u32).to_le_bytes());
    footer[18..].copy_from_slice(blake3::hash(&canonical).as_bytes());
    old.extend(pack(&footer)?);
    Ok(old)
}

#[test]
fn opens_and_heals_a_legacy_contiguous_archive() -> io::Result<()> {
    let old = historical_fixture(&protection_fixture()?, LEGACY_HEADER)?;
    let mut legacy = Archive::open(Cursor::new(&old))?;
    assert_eq!(legacy.verify()?.state(), GroupState::Intact);
    let temp = tempfile::tempdir()?;
    let output = temp.path().join("healed-v02.holo");
    legacy.heal(&output)?;
    assert_eq!(fs::read(output)?, old);
    Ok(())
}

#[test]
#[ignore = "synthetic recovery matrix, run in release mode"]
fn measure_recovery_patterns() -> io::Result<()> {
    use crate::CAPSULE;
    use std::time::Instant;

    let original = protection_fixture()?;
    let archive = Archive::open(Cursor::new(&original))?;
    let groups: Vec<_> = (0..archive.manifest.chunks.len())
        .map(|id| chunk_positions(&archive.manifest.chunks, id, true))
        .collect();
    let mut physical: Vec<_> = groups.iter().flatten().copied().collect();
    physical.sort_unstable();
    let protected_payload: usize = archive
        .manifest
        .chunks
        .iter()
        .map(|chunk| chunk.stored)
        .sum();
    let source_counts: Vec<_> = archive
        .manifest
        .chunks
        .iter()
        .map(|chunk| chunk.stored.div_ceil(1024))
        .collect();
    println!(
        "total={} B, stored={} B, data capsules={}, groups={:?}, source={:?}",
        original.len(),
        protected_payload,
        physical.len(),
        groups.iter().map(Vec::len).collect::<Vec<_>>(),
        source_counts
    );

    for percent in [5, 10, 20, 30] {
        let count = (physical.len() * percent).div_ceil(100);
        for profile in ["spread", "burst", "concentrated"] {
            let mut success = 0;
            let mut most_lost = 0;
            let mut smallest_margin = isize::MAX;
            let start = Instant::now();
            for seed in 1..=12_u32 {
                let mut rng = seed.wrapping_mul(0x9e37_79b9);
                let mut positions = match profile {
                    "concentrated" => {
                        let rotation = seed as usize % groups.len();
                        groups[rotation..]
                            .iter()
                            .chain(groups[..rotation].iter())
                            .flatten()
                            .copied()
                            .collect::<Vec<_>>()
                    }
                    _ => physical.clone(),
                };
                let selected = match profile {
                    "burst" => {
                        let index = rng as usize % (positions.len() - count + 1);
                        &positions[index..index + count]
                    }
                    "spread" => {
                        for index in 0..count {
                            rng ^= rng << 13;
                            rng ^= rng >> 17;
                            rng ^= rng << 5;
                            let pick = index + rng as usize % (positions.len() - index);
                            positions.swap(index, pick);
                        }
                        &positions[..count]
                    }
                    _ => &positions[..count],
                };
                let mut bytes = original.clone();
                for &offset in selected {
                    bytes[offset as usize..offset as usize + CAPSULE].fill(0);
                }
                for (slots, &source) in groups.iter().zip(&source_counts) {
                    let lost = slots.iter().filter(|slot| selected.contains(slot)).count();
                    most_lost = most_lost.max(lost);
                    let raw_margin = slots.len() as isize - lost as isize - source as isize;
                    smallest_margin = smallest_margin.min(raw_margin);
                }
                let report = Archive::open(Cursor::new(bytes))?.verify()?;
                success += usize::from(report.state() != GroupState::Missing);
            }
            println!(
                "{percent}% {profile}: {count} erased; {success}/12 recovered; max group lost={most_lost}; min margin={}; {:.2?} total",
                smallest_margin,
                start.elapsed()
            );
        }
    }
    Ok(())
}

#[test]
fn interleaving_can_save_a_burst_that_exhausts_a_contiguous_group() -> io::Result<()> {
    let mut interleaved = protection_fixture()?;
    let mut contiguous = historical_fixture(&interleaved, LEGACY_HEADER)?;
    let start = HEADER.len();
    let end = start + 12 * crate::CAPSULE;
    interleaved[start..end].fill(0);
    contiguous[start..end].fill(0);
    let interleaved = Archive::open(Cursor::new(interleaved))?.verify()?;
    let contiguous = Archive::open(Cursor::new(contiguous))?.verify()?;
    assert_eq!(interleaved.state(), GroupState::Recovered);
    assert_eq!(contiguous.state(), GroupState::Missing);
    Ok(())
}

#[test]
fn losing_an_entire_metadata_group_reports_which_group_is_missing() -> io::Result<()> {
    let original = protection_fixture()?;
    let archive = Archive::open(Cursor::new(&original))?;
    let manifest_start = u64::from_le_bytes(archive.footer[6..14].try_into().unwrap()) as usize;
    let footer_start = original.len() - protected_len(FOOTER_SIZE);
    for (group, range) in [
        ("manifest:0", manifest_start..footer_start),
        ("footer", footer_start..original.len()),
    ] {
        let mut damaged = original.clone();
        damaged[range].fill(0);
        let error = Archive::open(Cursor::new(damaged))
            .err()
            .expect("archive with missing metadata should fail to open");
        assert_eq!(error.kind(), ErrorKind::InvalidData);
        assert!(error.to_string().starts_with(group), "{error}");
    }
    Ok(())
}

#[test]
#[ignore = "exhaustive burst sweep on the synthetic archive"]
fn measure_interleaving_bursts() -> io::Result<()> {
    let interleaved = protection_fixture()?;
    let contiguous = historical_fixture(&interleaved, LEGACY_HEADER)?;
    let archive = Archive::open(Cursor::new(&interleaved))?;
    let slots: usize = archive
        .manifest
        .chunks
        .iter()
        .map(|chunk| protected_len(chunk.stored) / crate::CAPSULE)
        .sum();
    println!(
        "data capsules: {slots}; v0.2: {} B; v0.3: {} B",
        contiguous.len(),
        interleaved.len()
    );
    for percent in [5, 10, 20, 30] {
        let count = (slots * percent).div_ceil(100);
        let placements = slots - count + 1;
        for (profile, original) in [("v0.2", &contiguous), ("v0.3", &interleaved)] {
            let start = std::time::Instant::now();
            let mut recovered = 0;
            for slot in 0..placements {
                let mut damaged = original.clone();
                let offset = HEADER.len() + slot * crate::CAPSULE;
                damaged[offset..offset + count * crate::CAPSULE].fill(0);
                let report = Archive::open(Cursor::new(damaged))?.verify()?;
                recovered += usize::from(report.state() == GroupState::Recovered);
            }
            println!(
                "{percent}% {profile} {count} erased: {recovered}/{placements} recovered in {:.2?}",
                start.elapsed()
            );
        }
    }
    Ok(())
}

mod v05;

#[test]
fn semantic_index_ranks_bilingual_queries_and_survives_optional_index_loss() -> io::Result<()> {
    use std::time::Instant;

    let temp = tempfile::tempdir()?;
    let input = temp.path().join("input");
    fs::create_dir(&input)?;
    let corpus = [
        (
            "archive.md",
            "Cópias com restauração de arquivos após danos.",
        ),
        ("billing.txt", "Invoice tracking and client payments."),
        ("calendar.txt", "Calendário de reuniões e encontros."),
        ("photo.txt", "Hotel accommodation and travel photographs."),
    ];
    for (path, text) in corpus {
        fs::write(input.join(path), text)?;
    }
    let plain = temp.path().join("plain.holo");
    let output = temp.path().join("indexed.holo");
    super::pack_path(&input, &plain)?;
    let mut archive = Archive::open(File::open(&plain)?)?;
    assert!(archive.search_semantic("backup")?.is_none());
    let start = Instant::now();
    assert_eq!(archive.write_semantic_index(&output)?, corpus.len());
    let build = start.elapsed();
    let bytes = fs::read(&output)?;
    let mut archive = Archive::open(Trace {
        bytes: Cursor::new(bytes.clone()),
        reads: Vec::new(),
    })?;
    let queries = [
        ("backup recovery", "archive.md"),
        ("fatura cobrança", "billing.txt"),
        ("meeting schedule", "calendar.txt"),
        ("viagem hospedagem", "photo.txt"),
    ];
    let mut total = std::time::Duration::ZERO;
    for (query, expected) in queries {
        archive.source.reads.clear();
        let start = Instant::now();
        let hits = archive.search_semantic(query)?.unwrap();
        total += start.elapsed();
        assert_eq!(hits[0].path, expected);
        let (offset, length) = (hits[0].offset, hits[0].length);
        let data_end = u64::from_le_bytes(archive.footer[6..14].try_into().unwrap());
        assert!(
            archive
                .source
                .reads
                .iter()
                .all(|range| range.start >= data_end)
        );
        let mut passage = vec![0; length];
        assert_eq!(archive.read_range(expected, offset, &mut passage)?, length);
        assert_eq!(
            passage,
            corpus
                .iter()
                .find(|(p, _)| *p == expected)
                .unwrap()
                .1
                .as_bytes()
        );
        assert!(archive.search_text(query, 1024, 10)?.hits.is_empty());
    }
    assert!(archive.search_semantic("xyzzy")?.is_none());
    let start = archive.index_offset as usize;
    let protected = protected_len(archive.manifest.index.as_ref().unwrap().size);
    println!(
        "build={build:?} query_mean={:?} protected_index={protected} archive_delta={}",
        total / queries.len() as u32,
        bytes.len() as u64 - fs::metadata(plain)?.len()
    );
    let index = archive.index_outcome()?.unwrap().bytes.unwrap();
    let mut foreign: serde_json::Value = serde_json::from_slice(&index)?;
    foreign["model"] = serde_json::Value::String("different-model".into());
    let foreign = serde_json::to_vec(&foreign)?;
    let descriptor = super::semantic::IndexDescriptor::for_bytes(&foreign);
    let mut foreign_archive = Vec::new();
    archive.write_indexed_copy(&mut foreign_archive, Some((descriptor, &foreign)))?;
    let mut foreign_archive = Archive::open(Cursor::new(foreign_archive))?;
    assert!(foreign_archive.search_semantic("backup")?.is_none());
    let restored = temp.path().join("foreign-model");
    foreign_archive.extract(&restored)?;
    assert_eq!(
        fs::read(restored.join(corpus[0].0))?,
        corpus[0].1.as_bytes()
    );
    let mut recoverable = bytes.clone();
    recoverable[start..start + crate::CAPSULE].fill(0);
    let mut recoverable = Archive::open(Cursor::new(recoverable))?;
    assert!(recoverable.search_semantic("backup")?.is_some());
    assert_eq!(recoverable.verify()?.state(), GroupState::Recovered);

    for physically_removed in [false, true] {
        let mut damaged = bytes.clone();
        if physically_removed {
            damaged.drain(start..start + protected);
        } else {
            damaged[start..start + protected].fill(0);
        }
        let mut damaged = Archive::open(Cursor::new(damaged))?;
        assert!(damaged.search_semantic("backup")?.is_none());
        let out = temp.path().join(format!("restored-{physically_removed}"));
        damaged.extract(&out)?;
        assert_eq!(fs::read(out.join(corpus[0].0))?, corpus[0].1.as_bytes());
        let healed = temp
            .path()
            .join(format!("healed-{physically_removed}.holo"));
        damaged.heal(&healed)?;
        let mut healed = Archive::open(File::open(healed)?)?;
        assert_eq!(healed.verify()?.state(), GroupState::Intact);
        assert!(healed.manifest.index.is_none());
    }
    Ok(())
}
