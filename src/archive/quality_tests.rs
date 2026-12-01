use super::*;
use std::io::Cursor;

fn mutations(reference: &[u8], count: usize) -> impl Iterator<Item = Vec<u8>> + '_ {
    let mut state = 0x8430_74df_u32;
    (0..count).map(move |step| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let mut candidate = reference.to_vec();
        let offset = state as usize % candidate.len();
        if step % 3 == 0 {
            candidate.truncate(offset);
        } else {
            candidate[offset] ^= 1 << (state % 8);
        }
        candidate
    })
}

#[test]
fn stage8_archive_and_capsule_mutations_preserve_verified_content() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let input = root.path().join("sample.txt");
    let output = root.path().join("sample.holo");
    let original = b"Stage 8 sample text\n".repeat(400);
    fs::write(&input, &original)?;
    pack_path(&input, &output)?;
    let reference = fs::read(output)?;
    for candidate in mutations(&reference, 32) {
        let Ok(mut archive) = Archive::open(Cursor::new(candidate)) else {
            continue;
        };
        let mut output = vec![0; original.len()];
        if let Ok(count) = archive.read_range("sample.txt", 0, &mut output) {
            assert_eq!(count, original.len());
            assert_eq!(output, original);
        }
    }
    let capsule_frame = crate::pack(&original)?;
    for candidate in mutations(&capsule_frame[..crate::CAPSULE], 64) {
        assert!(crate::parse_capsule(&candidate).is_none());
    }
    Ok(())
}

#[test]
fn stage8_manifest_paths_dictionary_and_codec_mutations() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let raw = root.path().join("raw.bin");
    let package = root.path().join("test.hdict");
    let candidate = root.path().join("candidate.hdict");
    fs::write(&raw, b"some dictionary content".repeat(100))?;
    Dictionary::create(
        &raw,
        &package,
        Domain::parse("text")?,
        "AGPL-3.0-only",
        "test fixture",
    )?;
    for bytes in mutations(&fs::read(package)?, 64) {
        fs::write(&candidate, bytes)?;
        assert!(Dictionary::open(&candidate).is_err());
    }

    assert!(check_manifest_path_depth(&"a/".repeat(63), "a"));
    assert!(!check_manifest_path_depth(&"a/".repeat(64), "a"));
    let output = root.path().join("raw.holo");
    pack_path(&raw, &output)?;
    let archive = Archive::open(File::open(output)?)?;
    for bytes in mutations(&archive.canonical, 128) {
        if let Ok(manifest) = serde_json::from_slice::<Manifest>(&bytes) {
            let offset = u64::from_le_bytes(archive.footer[6..14].try_into().unwrap());
            let _ = manifest.validate(offset, HEADER[5]);
        }
    }

    let plain = vec![b'a'; CHUNK_MAX * 4];
    let compressed = zstd::bulk::compress(&plain, 3)?;
    let mut decoder = BlockDecoder::new(None, None)?;
    assert!(
        decoder
            .decode(codec::Coding::Zstd, compressed.clone(), CHUNK_MAX)
            .is_err()
    );
    for bytes in mutations(&compressed, 64) {
        if let Ok(decoded) = decoder.decode(codec::Coding::Zstd, bytes, CHUNK_MAX) {
            assert!(decoded.len() <= CHUNK_MAX);
        }
    }
    Ok(())
}

fn check_manifest_path_depth(prefix: &str, leaf: &str) -> bool {
    manifest::check_path(&format!("{prefix}{leaf}")).is_ok()
}

#[test]
fn stage8_independent_readers_keep_identical_results() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let input = root.path().join("data.txt");
    let output = root.path().join("data.holo");
    let text = "texto em português\n".repeat(10_000);
    fs::write(&input, &text)?;
    pack_path(&input, &output)?;
    std::thread::scope(|scope| -> io::Result<()> {
        let readers: Vec<_> = (0..4)
            .map(|offset| {
                let output = &output;
                let text = &text;
                scope.spawn(move || -> io::Result<()> {
                    let mut archive = Archive::open(File::open(output)?)?;
                    let mut bytes = [0; 8192];
                    let start = offset * 4000;
                    let count = archive.read_range("data.txt", start as u64, &mut bytes)?;
                    assert_eq!(count, bytes.len());
                    assert_eq!(bytes, text.as_bytes()[start..start + count]);
                    Ok(())
                })
            })
            .collect();
        for reader in readers {
            reader.join().unwrap()?;
        }
        Ok(())
    })
}
