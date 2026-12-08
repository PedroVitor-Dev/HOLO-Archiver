use std::fs;
use std::io;
use std::process::Command;

#[test]
fn cli_packs_lists_extracts_and_reads_legacy_archive() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    fs::create_dir_all(temp.path().join("input/empty"))?;
    fs::write(temp.path().join("input/notes.txt"), b"notes")?;
    fs::create_dir(temp.path().join("windows"))?;
    fs::write(temp.path().join("windows/crlf.txt"), b"a\r\nb\x07")?;
    fs::write(
        temp.path().join("legacy.holo"),
        holo_archiver::pack(b"legacy")?,
    )?;

    let run = |args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_holo"))
            .args(args)
            .current_dir(temp.path())
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap()
    };
    let stats = run(&["pack", "input", "new.holo"]);
    assert!(stats.contains("Original: 5 B | Unique: 5 B"));
    let list = run(&["list", "new.holo"]);
    assert_eq!(list, "dir\t-\tempty\nfile\t5\tnotes.txt\n");
    let archive_bytes = fs::metadata(temp.path().join("new.holo"))?.len();
    let notes_hash = blake3::hash(b"notes").to_hex();
    let detailed = run(&["list", "new.holo", "--long"]);
    let lines: Vec<_> = detailed.lines().collect();
    assert_eq!(
        lines[0],
        format!(
            "archive\tformat=0.7\tsource=folder\tindex=no\tbytes={archive_bytes}\tprotection=normal"
        )
    );
    assert_eq!(lines[1], "dir\t-\t-\t-\tempty");
    let fields: Vec<_> = lines[2].split('\t').collect();
    assert_eq!(fields[..2], ["file", "5"]);
    assert!(fields[2].parse::<u64>().is_ok_and(|stored| stored > 0));
    assert_eq!(fields[3..], [notes_hash.as_str(), "notes.txt"]);
    assert_eq!(lines.len(), 3);
    assert_eq!(
        run(&["--version"]),
        format!("holo {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(run(&["studio-protocol"]), "3\n");
    run(&["pack", "windows/crlf.txt", "crlf.holo"]);
    assert_eq!(
        run(&["preview", "crlf.holo", "crlf.txt", "0", "16"]),
        "a\r\nb\\u{7}"
    );
    assert!(
        run(&["list", "crlf.holo", "--long"]).starts_with("archive\tformat=0.7\tsource=file\t")
    );
    run(&["pack", "input", "old.holo", "--format", "0.5"]);
    let old = run(&["list", "old.holo", "--long"]);
    assert!(
        old.starts_with("archive\tformat=0.5\t")
            && old.lines().next().unwrap().ends_with("\tprotection=high")
    );
    run(&[
        "pack-items",
        "items.holo",
        "input",
        "windows/crlf.txt",
        "--protection",
        "high",
    ]);
    assert_eq!(
        run(&["list", "items.holo"]),
        "file\t5\tcrlf.txt\ndir\t-\tinput\ndir\t-\tinput/empty\nfile\t5\tinput/notes.txt\n"
    );
    run(&["pack", "input", "bare.holo", "--protection", "none"]);
    let bare = run(&["list", "bare.holo", "--long"]);
    assert!(bare.lines().next().unwrap().ends_with("\tprotection=none"));
    assert_eq!(run(&["preview", "new.holo", "notes.txt", "2", "8"]), "tes");
    assert_eq!(run(&["search", "new.holo", "tes"]), "2\tnotes.txt\n");
    assert_eq!(
        run(&["index", "new.holo", "indexed.holo"]),
        "Indexed 0 passages.\n"
    );
    assert_eq!(
        run(&["search", "indexed.holo", "tes", "--semantic"]),
        "2\tnotes.txt\n"
    );
    assert_eq!(
        run(&["preview", "indexed.holo", "notes.txt", "0", "5"]),
        "notes"
    );
    run(&["extract", "new.holo", "notes.txt", "selected.txt"]);
    assert_eq!(fs::read(temp.path().join("selected.txt"))?, b"notes");
    run(&["unpack", "new.holo", "restored"]);
    assert!(temp.path().join("restored/empty").is_dir());
    assert_eq!(fs::read(temp.path().join("restored/notes.txt"))?, b"notes");
    run(&["unpack", "legacy.holo", "old.txt"]);
    assert_eq!(fs::read(temp.path().join("old.txt"))?, b"legacy");
    run(&["pack", "old.txt", "single.holo"]);
    run(&["unpack-dir", "single.holo", "single-folder"]);
    assert_eq!(
        fs::read(temp.path().join("single-folder/old.txt"))?,
        b"legacy"
    );
    run(&["unpack", "single.holo", "single.txt"]);
    assert_eq!(fs::read(temp.path().join("single.txt"))?, b"legacy");
    Ok(())
}

#[test]
fn cli_verifies_heals_and_salvages_with_clear_exit_status() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    fs::write(temp.path().join("input.txt"), b"hello")?;
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_holo"))
            .args(args)
            .current_dir(temp.path())
            .output()
            .unwrap()
    };
    assert!(run(&["pack", "input.txt", "intact.holo"]).status.success());
    let original = fs::read(temp.path().join("intact.holo"))?;
    let mut damaged = original.clone();
    damaged[10] ^= 0xff;
    fs::write(temp.path().join("damaged.holo"), &damaged)?;
    let verification = run(&["verify", "damaged.holo"]);
    assert!(verification.status.success());
    assert!(String::from_utf8_lossy(&verification.stdout).contains("archive\tRecovered"));
    assert!(
        run(&["heal", "damaged.holo", "healed.holo"])
            .status
            .success()
    );
    assert_eq!(fs::read(temp.path().join("healed.holo"))?, original);
    assert_eq!(fs::read(temp.path().join("damaged.holo"))?, damaged);

    damaged[6..6 + 6612].fill(0);
    fs::write(temp.path().join("lost.holo"), damaged)?;
    let verification = run(&["verify", "lost.holo"]);
    assert_eq!(verification.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&verification.stdout).contains("archive\tMissing"));
    let salvage = run(&["salvage", "lost.holo", "out"]);
    assert!(salvage.status.success());
    assert!(String::from_utf8_lossy(&salvage.stdout).contains("missing\tinput.txt\t[0]"));
    assert!(!temp.path().join("out/input.txt").exists());
    Ok(())
}

#[test]
fn cli_resolves_dictionary_dependencies_by_digest() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    fs::create_dir(root.join("input"))?;
    let mut state = 0xd135_79ab_u32;
    let data: Vec<_> = (0..20_000)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        })
        .collect();
    fs::write(root.join("raw.dict"), &data)?;
    fs::write(root.join("input/related.bin"), &data)?;
    fs::write(root.join("input/plain.txt"), b"without dictionary")?;
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_holo"))
            .args(args)
            .current_dir(root)
            .output()
            .unwrap()
    };
    let success = |args: &[&str]| {
        let result = run(args);
        assert!(
            result.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap()
    };
    let create = success(&[
        "dict",
        "create",
        "raw.dict",
        "test.hdict",
        "binary",
        "CC0-1.0",
        "synthetic",
    ]);
    let digest = create
        .lines()
        .next()
        .unwrap()
        .strip_prefix("BLAKE3: ")
        .unwrap();
    assert!(success(&["dict", "inspect", "test.hdict"]).contains(digest));
    success(&["pack", "input", "baseline.holo"]);
    let pack = success(&["pack", "input", "dictionary.holo", "--dict", "test.hdict"]);
    assert!(pack.contains(digest));
    assert!(
        fs::metadata(root.join("dictionary.holo"))?.len()
            < fs::metadata(root.join("baseline.holo"))?.len()
    );
    assert!(success(&["list", "dictionary.holo"]).contains(digest));
    success(&["extract", "dictionary.holo", "plain.txt", "ordinary.txt"]);
    assert_eq!(fs::read(root.join("ordinary.txt"))?, b"without dictionary");

    let missing = run(&["verify", "dictionary.holo"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stdout).contains(digest));
    let missing = run(&["extract", "dictionary.holo", "related.bin", "missing.bin"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains(digest));
    assert!(!root.join("missing.bin").exists());

    success(&["dict", "import", "test.hdict", "cache"]);
    assert!(
        success(&["verify", "dictionary.holo", "--dict-dir", "cache"]).contains("archive\tIntact")
    );
    success(&[
        "unpack",
        "dictionary.holo",
        "restored",
        "--dict-dir",
        "cache",
    ]);
    assert_eq!(fs::read(root.join("restored/related.bin"))?, data);
    success(&[
        "heal",
        "dictionary.holo",
        "healed.holo",
        "--dict-dir",
        "cache",
    ]);
    assert_eq!(
        fs::read(root.join("healed.holo"))?,
        fs::read(root.join("dictionary.holo"))?
    );
    Ok(())
}

#[test]
fn cli_round_trips_a_selected_arithmetic_block() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let mut state = 0x1b56_c4e9_u32;
    let mut byte = 0_u8;
    let data: Vec<_> = (0..65_536)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let value = state as u8;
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
    fs::write(root.join("correlated.txt"), &data)?;
    let run = |args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_holo"))
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap()
    };
    let pack = run(&["pack", "correlated.txt", "correlated.holo"]);
    let counts = pack.split_once("arithmetic=").unwrap().1;
    assert!(!counts.starts_with("0/"), "{pack}");
    run(&["unpack", "correlated.holo", "restored.txt"]);
    assert_eq!(fs::read(root.join("restored.txt"))?, data);
    Ok(())
}

#[test]
fn cli_structured_profile_uses_columnar_codec_and_preserves_fallback() -> io::Result<()> {
    use std::fmt::Write;
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    fs::create_dir(root.join("input"))?;
    let mut logs = String::new();
    let mut mixed = String::new();
    for id in 0..3000 {
        writeln!(
            &mut logs,
            "request_id={id:07} status=ready duration={} attempts={} region=br",
            id * 371 % 529,
            id * 101 % 87
        )
        .unwrap();
        if id % 2 == 0 {
            writeln!(&mut mixed, "received id={id}").unwrap();
        } else {
            writeln!(&mut mixed, "(worker) state=ready, record={id}").unwrap();
        }
    }
    fs::write(root.join("input/normal.log"), logs.as_bytes())?;
    fs::write(root.join("input/mixed.log"), mixed.as_bytes())?;
    let run = |args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_holo"))
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap()
    };
    let base = run(&["pack", "input", "baseline.holo", "--no-structured"]);
    assert!(base.contains("columnar=0/0"));
    let encoded = run(&["pack", "input", "structured.holo"]);
    run(&["pack", "input", "explicit.holo", "--structured"]);
    assert_eq!(
        fs::read(root.join("structured.holo"))?,
        fs::read(root.join("explicit.holo"))?
    );
    assert!(
        !encoded.split_once("columnar=").unwrap().1.starts_with("0/"),
        "{encoded}"
    );
    assert!(
        fs::metadata(root.join("structured.holo"))?.len()
            < fs::metadata(root.join("baseline.holo"))?.len()
    );
    assert!(run(&["verify", "structured.holo"]).contains("archive\tIntact"));
    run(&["unpack", "structured.holo", "restored"]);
    assert_eq!(fs::read(root.join("restored/normal.log"))?, logs.as_bytes());
    assert_eq!(fs::read(root.join("restored/mixed.log"))?, mixed.as_bytes());
    let clean = fs::read(root.join("structured.holo"))?;
    let mut damaged = clean.clone();
    damaged[6..6 + 1102].fill(0);
    fs::write(root.join("damaged-structured.holo"), damaged)?;
    assert!(run(&["verify", "damaged-structured.holo"]).contains("archive\tRecovered"));
    run(&["heal", "damaged-structured.holo", "healed-structured.holo"]);
    assert_eq!(fs::read(root.join("healed-structured.holo"))?, clean);
    Ok(())
}

#[test]
fn cli_reports_phase_timers_only_when_profiling() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    fs::create_dir(temp.path().join("input"))?;
    fs::write(temp.path().join("input/notes.txt"), b"profiled notes")?;
    let run = |args: &[&str], profile: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_holo"));
        command.args(args).current_dir(temp.path());
        if profile {
            command.env("HOLO_PROFILE", "1");
        } else {
            command.env_remove("HOLO_PROFILE");
        }
        let result = command.output().unwrap();
        assert!(result.status.success(), "{args:?}");
        String::from_utf8(result.stderr).unwrap()
    };
    assert_eq!(run(&["pack", "input", "quiet.holo"], false), "");
    let phases = |stderr: String| -> Vec<String> {
        stderr
            .lines()
            .map(|line| {
                let fields: Vec<_> = line.split('\t').collect();
                assert_eq!(fields.len(), 4, "{line}");
                assert_eq!(fields[0], "profile");
                assert!(fields[2].parse::<u64>().unwrap() > 0);
                fields[3].parse::<u64>().unwrap();
                fields[1].to_owned()
            })
            .collect()
    };
    let packed = phases(run(&["pack", "input", "profiled.holo"], true));
    for phase in [
        "scan",
        "source-read",
        "encode",
        "protect",
        "manifest",
        "total",
    ] {
        assert!(packed.iter().any(|name| name == phase), "{packed:?}");
    }
    let restored = phases(run(&["unpack-dir", "profiled.holo", "restored"], true));
    for phase in [
        "open",
        "archive-read",
        "decode",
        "output-write",
        "sync",
        "total",
    ] {
        assert!(restored.iter().any(|name| name == phase), "{restored:?}");
    }
    assert_eq!(restored.last().map(String::as_str), Some("total"));
    assert_eq!(
        fs::read(temp.path().join("restored/notes.txt"))?,
        b"profiled notes"
    );
    Ok(())
}

#[test]
fn cli_reports_extraction_progress_only_when_asked() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let input = temp.path().join("input");
    fs::create_dir_all(input.join("nested"))?;
    let mut sizes = 0;
    for index in 0..24_u32 {
        let text = format!("line {index}\n").repeat(200 + index as usize * 50);
        sizes += text.len() as u64;
        fs::write(input.join("nested").join(format!("{index}.txt")), text)?;
    }
    let large: Vec<u8> = (0..3_000_000_u32)
        .map(|value| (value * 7 % 251) as u8)
        .collect();
    sizes += large.len() as u64;
    fs::write(input.join("large.bin"), &large)?;
    let run = |args: &[&str], progress: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_holo"));
        command.args(args).current_dir(temp.path());
        if progress {
            command.env("HOLO_PROGRESS", "1");
        } else {
            command.env_remove("HOLO_PROGRESS");
        }
        let result = command.output().unwrap();
        assert!(result.status.success(), "{args:?}");
        String::from_utf8(result.stderr).unwrap()
    };
    // Each line is `progress`, done bytes, total bytes, done files and total files.
    let reports = |stderr: String| -> Vec<[u64; 4]> {
        stderr
            .lines()
            .map(|line| {
                let fields: Vec<_> = line.split('\t').collect();
                assert_eq!(fields.len(), 5, "{line}");
                assert_eq!(fields[0], "progress");
                std::array::from_fn(|index| fields[index + 1].parse().unwrap())
            })
            .collect()
    };
    assert_eq!(run(&["pack", "input", "archive.holo"], true), "");
    assert_eq!(run(&["unpack-dir", "archive.holo", "quiet"], false), "");

    let folder = reports(run(&["unpack-dir", "archive.holo", "restored"], true));
    assert!(
        folder
            .windows(2)
            .all(|pair| (0..4).all(|i| pair[0][i] <= pair[1][i]))
    );
    assert_eq!(folder.last(), Some(&[sizes, sizes, 25, 25]));
    assert_eq!(fs::read(temp.path().join("restored/large.bin"))?, large);

    let entry = reports(run(
        &["extract", "archive.holo", "large.bin", "large.bin"],
        true,
    ));
    let total = large.len() as u64;
    assert_eq!(entry.last(), Some(&[total, total, 1, 1]));
    Ok(())
}

#[test]
fn cli_speaks_the_chosen_language_and_keeps_pipes_in_english() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    fs::write(temp.path().join("plain.txt"), b"not an archive")?;
    // The saved choice goes to a temporary profile, never to the real one.
    let run = |language: Option<&str>, args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_holo"));
        command
            .args(args)
            .current_dir(temp.path())
            .env("LOCALAPPDATA", temp.path())
            .env("HOME", temp.path())
            .env("XDG_CONFIG_HOME", temp.path().join("config"))
            .env_remove("HOLO_LANG");
        if let Some(language) = language {
            command.env("HOLO_LANG", language);
        }
        command.output().unwrap()
    };
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();

    let english = run(None, &["list", "plain.txt"]);
    assert!(!english.status.success());
    assert_eq!(
        text(english.stderr),
        "holo: archive is missing its footer\n"
    );
    let spanish = run(Some("es-MX"), &["list", "plain.txt"]);
    assert_eq!(
        text(spanish.stderr),
        "holo: no es un archivo HOLO o le falta el final\n"
    );
    let arabic = run(Some("ar"), &["language"]);
    assert!(text(arabic.stdout).starts_with("اللغة: العربية (ar)\n"));

    let saved = run(None, &["language", "set", "fr-CA"]);
    assert!(saved.status.success(), "{}", text(saved.stderr));
    let list = text(run(None, &["language", "list"]).stdout);
    assert!(
        list.contains("fr\tFrançais\tpending-review\tactive\n"),
        "{list}"
    );
    assert!(list.contains("pt-BR\tPortuguês\treviewed\t-\n"), "{list}");
    let unsupported = run(None, &["language", "set", "zh-TW"]);
    assert!(!unsupported.status.success());
    assert!(run(None, &["language", "auto"]).status.success());
    let list = text(run(Some("bn"), &["language", "list"]).stdout);
    assert!(list.contains("bn\tবাংলা\tpending-review\tactive\n"), "{list}");
    Ok(())
}
