use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// _start reads seed from writable data and carries it through zero-filled BSS.
fn elf(data_flags: u32, data_address: u64, data_size: u64) -> Vec<u8> {
    let code = [
        0x1000_8002_u32, // adr x2, 0x2000
        0xf940_0043,     // ldr x3, [x2]
        0xf940_0444,     // ldr x4, [x2, #8]
        0x8b00_0063,     // add x3, x3, x0
        0x8b04_0063,     // add x3, x3, x4
        0xf900_0443,     // str x3, [x2, #8]
        0xf940_0440,     // ldr x0, [x2, #8]
        0xd65f_03c0,     // ret
    ];
    let mut bytes = vec![0; 0x308];
    put(&mut bytes, 0, b"\x7fELF\x02\x01\x01");
    put(&mut bytes, 16, &[2, 0, 183, 0, 1, 0, 0, 0]);
    put(&mut bytes, 24, &0x1000u64.to_le_bytes());
    put(&mut bytes, 32, &64u64.to_le_bytes());
    put(&mut bytes, 52, &[64, 0, 56, 0, 2, 0]);
    for (pos, address, offset, stored, size, flags) in [
        (64, 0x1000_u64, 0x200_u64, 32_u64, 32_u64, 5_u32),
        (120, data_address, 0x300, 8, data_size, data_flags),
    ] {
        put(&mut bytes, pos, &1u32.to_le_bytes());
        put(&mut bytes, pos + 4, &flags.to_le_bytes());
        put(&mut bytes, pos + 8, &offset.to_le_bytes());
        put(&mut bytes, pos + 16, &address.to_le_bytes());
        put(&mut bytes, pos + 32, &stored.to_le_bytes());
        put(&mut bytes, pos + 40, &size.to_le_bytes());
    }
    for (index, word) in code.into_iter().enumerate() {
        put(&mut bytes, 0x200 + index * 4, &word.to_le_bytes());
    }
    put(&mut bytes, 0x300, &17u64.to_le_bytes());
    bytes
}

fn put(target: &mut [u8], offset: usize, data: &[u8]) {
    target[offset..offset + data.len()].copy_from_slice(data);
}

fn write(dir: &Path, name: &str, data: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, data).unwrap();
    path
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_holo"))
}

fn program(verb: &str, path: &Path) -> Command {
    let mut c = cli();
    c.args(["reverse", "program", verb]).arg(path);
    c
}

fn run(c: &mut Command) -> String {
    let output = c.output().unwrap();
    assert!(
        output.status.success(),
        "{c:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn fail(c: &mut Command) -> Output {
    let output = c.output().unwrap();
    assert!(!output.status.success(), "{c:?} unexpectedly succeeded");
    output
}

#[test]
fn accounts_elf_segments_and_rejects_ambiguous_or_ineligible_images() {
    let dir = tempfile::tempdir().unwrap();
    let normal = elf(6, 0x2000, 16);
    let file = write(dir.path(), "static.elf", &normal);
    let raw = run(program("plan", &file).args(["--json", "--map-elf"]));
    let report: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(report["mapped_segments"], 2);
    assert_eq!(report["mapped_bytes"], 48);
    assert_eq!(report["initialized_image_bytes"], 40);
    let raw = run(program("plan", &file).arg("--json"));
    assert_eq!(
        serde_json::from_str::<Value>(&raw).unwrap()["mapped_segments"],
        0
    );

    let mut dynamic = normal;
    put(&mut dynamic, 120, &2u32.to_le_bytes()); // PT_DYNAMIC
    for (bytes, reason) in [
        (dynamic, "statically linked ELF"),
        (elf(6, 0x1010, 16), "overlapping ELF memory segments"),
        (elf(6, 0x2000, 1024 * 1024 + 1), "mapped or 128 KiB"),
        (elf(7, 0x2000, 16), "writable executable segment"),
    ] {
        fs::write(&file, bytes).unwrap();
        let output = dir.path().join("absent.c");
        let error = fail(program("source", &file).arg(&output).arg("--map-elf"));
        assert!(String::from_utf8_lossy(&error.stderr).contains(reason));
        assert!(!output.exists());
    }
}

#[test]
#[ignore = "requires a host compiler selected with HOLO_TEST_CC"]
fn initializes_global_data_and_bss_and_enforces_segment_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let compiler =
        std::env::var_os("HOLO_TEST_CC").expect("set HOLO_TEST_CC to a configured compiler");
    let data = elf(6, 0x2000, 16);
    let file = write(dir.path(), "static.elf", &data);
    let archive = dir.path().join("static.holo");
    run(cli().arg("pack").arg(&file).arg(&archive));
    let binary = dir
        .path()
        .join(format!("mapped{}", std::env::consts::EXE_SUFFIX));
    run(program("build", &archive)
        .arg(&binary)
        .args(["--entry", "static.elf", "--map-elf", "--compiler"])
        .arg(&compiler));
    for input in [0u64, 9, 227, u64::MAX] {
        let expected = 17u64.wrapping_add(input);
        let result = run(Command::new(&binary).arg(input.to_string()));
        assert!(result.starts_with(&format!("result={expected} steps=")));
    }
    assert_eq!(fs::read(&file).unwrap(), data);

    let readonly = write(dir.path(), "readonly.elf", &elf(4, 0x2000, 16));
    let binary = dir
        .path()
        .join(format!("readonly{}", std::env::consts::EXE_SUFFIX));
    run(program("build", &readonly)
        .arg(&binary)
        .args(["--map-elf", "--compiler"])
        .arg(&compiler));
    let failure = fail(&mut Command::new(binary));
    assert_eq!(failure.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&failure.stderr).contains("permissions"));
}
