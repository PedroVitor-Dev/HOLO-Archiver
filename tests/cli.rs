use std::fs;
use std::io;
use std::process::Command;

#[test]
fn cli_packs_lists_extracts_and_reads_legacy_archive() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    fs::create_dir_all(temp.path().join("input/empty"))?;
    fs::write(temp.path().join("input/notes.txt"), b"notes")?;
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
    run(&["extract", "new.holo", "notes.txt", "selected.txt"]);
    assert_eq!(fs::read(temp.path().join("selected.txt"))?, b"notes");
    run(&["unpack", "new.holo", "restored"]);
    assert!(temp.path().join("restored/empty").is_dir());
    assert_eq!(fs::read(temp.path().join("restored/notes.txt"))?, b"notes");
    run(&["unpack", "legacy.holo", "old.txt"]);
    assert_eq!(fs::read(temp.path().join("old.txt"))?, b"legacy");
    run(&["pack", "old.txt", "single.holo"]);
    run(&["unpack", "single.holo", "single.txt"]);
    assert_eq!(fs::read(temp.path().join("single.txt"))?, b"legacy");
    Ok(())
}
