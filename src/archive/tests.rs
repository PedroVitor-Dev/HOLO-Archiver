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
    let disjoint_file = original
        .manifest
        .entries
        .iter()
        .find(|entry| entry.path == "dados!")
        .unwrap();
    let disjoint_chunk = &original.manifest.chunks[disjoint_file.file.as_ref().unwrap().chunks[0]];
    let disjoint_start = disjoint_chunk.offset;
    let disjoint_end = disjoint_start + protected_len(disjoint_chunk.stored) as u64;
    assert!(matches!(disjoint_chunk.codec, Codec::Zstd));
    assert!(
        original
            .manifest
            .chunks
            .iter()
            .any(|chunk| matches!(chunk.codec, Codec::Raw))
    );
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

    bytes[disjoint_start as usize..disjoint_end as usize].fill(0);
    let mut archive = Archive::open(Trace {
        bytes: Cursor::new(bytes),
        reads: Vec::new(),
    })?;
    assert!(
        archive
            .entries()
            .any(|entry| entry.path == "dados/vazio" && entry.size.is_none())
    );
    let selected = temp.path().join("selected.bin");
    archive.extract_file("dados/cópia.bin", &selected)?;
    assert_eq!(fs::read(&selected)?, shared);
    assert!(
        archive
            .source
            .reads
            .iter()
            .all(|read| read.end <= disjoint_start || read.start >= disjoint_end)
    );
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
                chunks: vec![],
                entries
            }
            .validate(HEADER.len() as u64)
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
    let entry = archive.manifest.entries[0].file.as_ref().unwrap();
    let result = decode_file(&mut archive.source, &archive.manifest, entry, Full);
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
