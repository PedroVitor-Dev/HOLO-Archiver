//! Original test inputs with the known guest function (a * 3 + b) ^ 255.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

const PPC: [u32; 4] = [0x1c63_0003, 0x7c63_2214, 0x6863_00ff, 0x4e80_0020];
const ARM: [u32; 4] = [0x0b00_0400, 0x0b01_0000, 0x5200_1c00, 0xd65f_03c0];

fn holo() -> Command {
    Command::new(env!("CARGO_BIN_EXE_holo"))
}

fn run(command: &mut Command) -> String {
    let out = command.output().unwrap();
    assert!(
        out.status.success(),
        "command {command:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn failure(command: &mut Command) -> Output {
    let out = command.output().unwrap();
    assert!(!out.status.success(), "unexpected success: {command:?}");
    out
}

fn json(command: &mut Command) -> Value {
    serde_json::from_str(&run(command)).unwrap()
}

fn reverse(verb: &str, file: &Path) -> Command {
    let mut command = holo();
    command.args(["reverse", verb]).arg(file);
    command
}

fn write(dir: &Path, name: &str, data: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, data).unwrap();
    path
}

fn put(bytes: &mut [u8], offset: usize, data: &[u8]) {
    bytes[offset..offset + data.len()].copy_from_slice(data);
}

fn ps3() -> Vec<u8> {
    let mut elf = vec![0; 0x200];
    put(&mut elf, 0, b"\x7fELF\x02\x02\x01");
    put(&mut elf, 16, &2u16.to_be_bytes());
    put(&mut elf, 18, &21u16.to_be_bytes());
    put(&mut elf, 20, &1u32.to_be_bytes());
    put(&mut elf, 24, &0x10000u64.to_be_bytes());
    put(&mut elf, 32, &64u64.to_be_bytes());
    put(&mut elf, 40, &0x140u64.to_be_bytes());
    put(&mut elf, 52, &[0, 64, 0, 56, 0, 1, 0, 64, 0, 3, 0, 2]);

    // A single RX PT_LOAD, .text and the section name table.
    put(&mut elf, 64, &1u32.to_be_bytes());
    put(&mut elf, 68, &5u32.to_be_bytes());
    put(&mut elf, 72, &0x100u64.to_be_bytes());
    put(&mut elf, 80, &0x10000u64.to_be_bytes());
    put(&mut elf, 96, &16u64.to_be_bytes());
    put(&mut elf, 104, &16u64.to_be_bytes());
    put(&mut elf, 112, &16u64.to_be_bytes());

    for (index, word) in PPC.into_iter().enumerate() {
        put(&mut elf, 0x100 + index * 4, &word.to_be_bytes());
    }
    let names = b"\0.text\0.shstrtab\0";
    put(&mut elf, 0x120, names);
    put(&mut elf, 0x180, &1u32.to_be_bytes());
    put(&mut elf, 0x184, &1u32.to_be_bytes());
    put(&mut elf, 0x188, &6u64.to_be_bytes());
    put(&mut elf, 0x190, &0x10000u64.to_be_bytes());
    put(&mut elf, 0x198, &0x100u64.to_be_bytes());
    put(&mut elf, 0x1a0, &16u64.to_be_bytes());
    put(&mut elf, 0x1c0, &7u32.to_be_bytes());
    put(&mut elf, 0x1c4, &3u32.to_be_bytes());
    put(&mut elf, 0x1d8, &0x120u64.to_be_bytes());
    put(&mut elf, 0x1e0, &(names.len() as u64).to_be_bytes());
    elf
}

fn nro(words: [u32; 4]) -> Vec<u8> {
    let mut nro = vec![0; 0x200];
    put(&mut nro, 0x10, b"NRO0");
    put(&mut nro, 0x18, &0x100u32.to_le_bytes());
    put(&mut nro, 0x24, &0x100u32.to_le_bytes());
    for (index, word) in words.into_iter().enumerate() {
        put(&mut nro, 0x80 + index * 4, &word.to_le_bytes());
    }
    put(&mut nro, 0x100, b"ASET");
    put(&mut nro, 0x118, &56u64.to_le_bytes());
    put(&mut nro, 0x120, &10u64.to_le_bytes());
    put(&mut nro, 0x138, b"HOLO Score");
    nro
}

#[test]
fn validates_gba_headers_on_disk_and_in_archives() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = [0u8; 0x200];
    put(&mut bytes, 0, &0xea00_002eu32.to_le_bytes());
    put(&mut bytes, 0xa0, b"HOLO CART");
    put(&mut bytes, 0xac, b"H0LE");
    bytes[0xb2] = 0x96;
    bytes[0xbc] = 3;
    bytes[0xbd] = bytes[0xa0..0xbd]
        .iter()
        .fold(0xe7u8, |value, byte| value.wrapping_sub(*byte));
    let rom = write(dir.path(), "cartucho.bin", &bytes);
    let general = json(reverse("inspect", &rom).arg("--json"));
    assert_eq!(general["format"], "Game Boy Advance ROM");
    assert_eq!(general["architecture"], "ARM7TDMI");

    let expected =
        serde_json::json!({"title": "HOLO CART", "game_code": "H0LE", "revision": 3, "size": 512});
    assert_eq!(
        json(holo().args(["reverse", "gba", "inspect"]).arg(&rom)),
        expected
    );
    let archive = dir.path().join("jogos.holo");
    run(holo().arg("pack").arg(&rom).arg(&archive));
    assert_eq!(
        json(
            holo()
                .args(["reverse", "gba", "inspect"])
                .arg(&archive)
                .args(["--entry", "cartucho.bin"])
        ),
        expected
    );

    bytes[0xbd] ^= 1;
    fs::write(&rom, bytes).unwrap();
    let invalid = failure(holo().args(["reverse", "gba", "inspect"]).arg(&rom));
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("checksum"));
    fs::write(&rom, &bytes[..191]).unwrap();
    failure(holo().args(["reverse", "gba", "inspect"]).arg(&rom));
}

#[test]
fn recognizes_all_nintendo_64_byte_orders() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = vec![0; 0x1004];
    put(&mut bytes, 0, b"\x80\x37\x12\x40");
    put(&mut bytes, 8, &0x8000_0400u32.to_be_bytes());
    put(&mut bytes, 0x20, b"HOLO CART");
    put(&mut bytes, 0x3b, b"NHLE\x03");
    let cartridge = |name: &str| {
        let mut command = holo();
        command
            .args(["reverse", "n64", "inspect"])
            .arg(dir.path().join(name));
        command
    };
    for (order, unit) in [("z64", 1), ("v64", 2), ("n64", 4)] {
        let mut encoded = bytes.clone();
        encoded.chunks_exact_mut(unit).for_each(<[u8]>::reverse);
        let name = format!("cartucho.{order}");
        let rom = write(dir.path(), &name, &encoded);
        let expected = serde_json::json!({
            "title": "HOLO CART", "game_code": "NHLE", "revision": 3,
            "entrypoint": 0x8000_0400u32, "byte_order": order, "size": 0x1004
        });
        assert_eq!(json(&mut cartridge(&name)), expected);
        let report = json(reverse("inspect", &rom).arg("--json"));
        assert_eq!(report["format"], "Nintendo 64 ROM");
        assert_eq!(report["architecture"], "MIPS III");
        if order == "v64" {
            let archive = dir.path().join("jogos.holo");
            run(holo().arg("pack").arg(&rom).arg(&archive));
            assert_eq!(
                json(cartridge("jogos.holo").args(["--entry", &name])),
                expected
            );
        }
    }
    let short = write(dir.path(), "truncado.z64", &bytes[..0x1000]);
    failure(holo().args(["reverse", "n64", "inspect"]).arg(short));
    put(&mut bytes, 8, &0x8000_0401u32.to_be_bytes());
    write(dir.path(), "entrada-invalida.z64", &bytes);
    failure(&mut cartridge("entrada-invalida.z64"));
}

#[test]
fn analyzes_guest_code_and_exports_only_the_requested_region() {
    let dir = tempfile::tempdir().unwrap();
    let binary = write(dir.path(), "PS3 program.dat", &ps3());
    let report = json(reverse("inspect", &binary).arg("--json"));
    assert_eq!(report["format"], "ELF64");
    assert_eq!(report["architecture"], "PowerPC64");
    assert_eq!(report["entry_address"], 0x10000);
    assert_eq!(report["can_translate"], true);
    assert_eq!(report["regions"][1]["name"], ".text");
    assert!(run(reverse("disassemble", &binary).args(["--address", "0x10000"])).contains("mulli"));
    assert!(
        run(reverse("decompile", &binary).args(["--address", "0x10000"]))
            .contains("holo_recompiled_u32")
    );

    let folder = dir.path().join("PS3 Disc");
    fs::create_dir_all(folder.join("PS3_GAME/USRDIR")).unwrap();
    fs::copy(&binary, folder.join("PS3_GAME/USRDIR/EBOOT.BIN")).unwrap();
    let report = json(reverse("inspect", &folder).arg("--json"));
    assert!(
        report["evidence"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line.as_str().unwrap().contains("PS3 disc layout"))
    );

    let switch = write(dir.path(), "Switch homebrew.bin", &nro(ARM));
    let report = json(reverse("inspect", &switch).arg("--json"));
    assert_eq!(report["format"], "Switch NRO");
    assert_eq!(report["regions"][1]["name"], "control.nacp");
    let new = dir.path().join("control.nacp");
    run(reverse("extract-region", &switch).arg("1").arg(&new));
    assert_eq!(fs::read(&new).unwrap(), b"HOLO Score");
    failure(reverse("extract-region", &switch).arg("1").arg(&new));
    assert_eq!(fs::read(&new).unwrap(), b"HOLO Score");
    assert!(
        run(reverse("disassemble", &switch).args(["--address", "0x80"]))
            .contains("eor w0, w0, #0xff")
    );

    let archive = dir.path().join("wrapped.holo");
    run(holo().arg("pack").arg(&switch).arg(&archive));
    let report =
        json(reverse("inspect", &archive).args(["--entry", "Switch homebrew.bin", "--json"]));
    assert_eq!(report["format"], "Switch NRO");
    let strings = json(reverse("strings", &archive).args([
        "--entry",
        "Switch homebrew.bin",
        "--offset",
        "0x138",
        "--json",
    ]));
    assert_eq!(strings["found"][0]["text"], "HOLO Score");
    let code = run(reverse("decompile", &archive).args([
        "--entry",
        "Switch homebrew.bin",
        "--address",
        "0x80",
    ]));
    assert!(code.contains("0x000000ffu"));
}

#[test]
fn reports_console_packaging_without_guessing_at_encrypted_or_unknown_code() {
    let dir = tempfile::tempdir().unwrap();
    let mut nso = vec![0; 0x110];
    put(&mut nso, 0, b"NSO0");
    put(&mut nso, 0x10, &0x100u32.to_le_bytes());
    put(&mut nso, 0x14, &0x4000u32.to_le_bytes());
    put(&mut nso, 0x18, &16u32.to_le_bytes());
    for (index, word) in ARM.into_iter().enumerate() {
        put(&mut nso, 0x100 + index * 4, &word.to_le_bytes());
    }
    let nso_file = write(dir.path(), "main", &nso);
    assert_eq!(
        json(reverse("inspect", &nso_file).arg("--json"))["format"],
        "Switch NSO"
    );
    assert!(run(reverse("decompile", &nso_file).args(["--address", "0x4000"])).contains("AArch64"));

    put(&mut nso, 0x0c, &1u32.to_le_bytes());
    put(&mut nso, 0x60, &16u32.to_le_bytes());
    fs::write(&nso_file, &nso).unwrap();
    let report = json(reverse("inspect", &nso_file).arg("--json"));
    assert_eq!(report["regions"][0]["compressed"], true);
    assert_eq!(report["can_translate"], false);
    failure(reverse("decompile", &nso_file).args(["--address", "0x4000"]));

    let mut package = vec![0; 56];
    put(&mut package, 0, b"PFS0");
    put(&mut package, 4, &1u32.to_le_bytes());
    put(&mut package, 8, &12u32.to_le_bytes());
    put(&mut package, 24, &4u64.to_le_bytes());
    put(&mut package, 40, b"../game.nca\0");
    put(&mut package, 52, b"data");
    let nsp = write(dir.path(), "game.nsp", &package);
    let report = json(reverse("inspect", &nsp).arg("--json"));
    assert_eq!(report["format"], "PFS0 / Switch NSP");
    assert_eq!(report["regions"][0]["name"], "../game.nca");
    let extract = dir.path().join("explicit.bin");
    run(reverse("extract-region", &nsp).arg("0").arg(&extract));
    assert_eq!(fs::read(extract).unwrap(), b"data");
    assert!(!dir.path().join("game.nca").exists());

    let elf = Path::new(env!("CARGO_BIN_EXE_holo"));
    let report = json(reverse("inspect", elf).arg("--json"));
    if cfg!(windows) {
        assert_eq!(report["format"], "PE32+");
        assert!(
            report["regions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|region| region["name"] == ".text")
        );
    }
    let blocked = write(dir.path(), "EBOOT.BIN", b"SCE\0example");
    let report = json(reverse("inspect", &blocked).arg("--json"));
    assert_eq!(report["format"], "Sony SELF/SPRX");
    assert_eq!(report["can_translate"], false);
    let unknown = write(dir.path(), "unknown.nca", b"Not a console header");
    assert_eq!(
        json(reverse("inspect", &unknown).arg("--json"))["confidence"],
        "hint"
    );
}

#[test]
fn refuses_truncated_metadata_unsafe_ranges_and_unmodeled_code() {
    let dir = tempfile::tempdir().unwrap();
    let truncated = write(dir.path(), "broken.elf", &ps3()[..90]);
    failure(&mut reverse("inspect", &truncated));
    let bad = write(dir.path(), "broken.nro", &nro(ARM)[..0x102]);
    assert_eq!(
        json(reverse("inspect", &bad).arg("--json"))["regions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    fs::write(&bad, &nro(ARM)[..0x110]).unwrap();
    failure(&mut reverse("inspect", &bad));

    let mut words = ARM;
    words[0] = 0xb940_0020; // ldr w0, [x1]: outside the pure routine contract.
    let file = write(dir.path(), "memory.nro", &nro(words));
    let before = fs::read(&file).unwrap();
    assert!(
        run(reverse("disassemble", &file).args(["--address", "0x80"]))
            .contains("outside the supported subset")
    );
    let output = dir.path().join("unwritten.c");
    let error = failure(
        reverse("decompile", &file)
            .arg(&output)
            .args(["--address", "0x80"]),
    );
    assert!(String::from_utf8_lossy(&error.stderr).contains("unsupported instruction"));
    assert!(!output.exists());
    assert_eq!(fs::read(&file).unwrap(), before);
    failure(reverse("decompile", &file).args(["--address", "0x10"])); // NRO header
    failure(reverse("decompile", &file).args(["--address", "0x81"])); // alignment
    failure(reverse("hex", &file).args(["--offset", "0xffffffffffffffff"]));
    failure(reverse("hex", &file).args(["--length", "4097"]));

    let file = write(
        dir.path(),
        "uninitialized.nro",
        &nro([0x0b02_0000, ARM[3], 0, 0]),
    ); // add w0, w0, w2
    let error = failure(reverse("decompile", &file).args(["--address", "0x80"]));
    assert!(String::from_utf8_lossy(&error.stderr).contains("outside the initialized u32 inputs"));
}

#[test]
#[ignore = "requires a native C compiler selected with HOLO_TEST_CC"]
fn links_and_runs_recompiled_ps3_and_switch_routines() {
    let compiler = std::env::var_os("HOLO_TEST_CC").expect("set HOLO_TEST_CC to clang or cl.exe");
    let dir = tempfile::tempdir().unwrap();
    let harness = write(dir.path(), "check.rs", br#"
unsafe extern "C" { fn holo_recompiled_u32(a: u32, b: u32) -> u32; }
fn main() {
    for (a, b) in [(0u32, 0), (1, 5), (13, 51), (u32::MAX, 1), (1 << 31, 1 << 31), (0x12345678, 0x98765432)] {
        assert_eq!(unsafe { holo_recompiled_u32(a, b) }, a.wrapping_mul(3).wrapping_add(b) ^ 255);
    }
    let mut a = 0xc20177a7u32;
    let mut b = 0x789abcdeu32;
    for _ in 0..100_000 {
        a = a.wrapping_mul(1664525).wrapping_add(1013904223);
        b = b.rotate_left(5) ^ a;
        assert_eq!(unsafe { holo_recompiled_u32(a, b) }, a.wrapping_mul(3).wrapping_add(b) ^ 255);
    }
}
"#);
    for (name, bytes, address) in [("ppu", ps3(), "0x10000"), ("arm", nro(ARM), "0x80")] {
        let guest = write(dir.path(), name, &bytes);
        let object = dir.path().join(format!(
            "{name}.{}",
            if cfg!(windows) { "obj" } else { "o" }
        ));
        let linked = dir
            .path()
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        run(reverse("recompile", &guest)
            .arg(&object)
            .args(["--address", address, "--compiler"])
            .arg(&compiler));
        let mut link_arg = std::ffi::OsString::from("link-arg=");
        link_arg.push(&object);
        run(Command::new("rustc")
            .arg("--edition=2024")
            .args(["-O", "-C"])
            .arg(link_arg)
            .arg(&harness)
            .arg("-o")
            .arg(&linked));
        run(&mut Command::new(linked));
    }
}
