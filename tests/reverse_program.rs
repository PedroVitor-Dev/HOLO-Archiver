use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

const ARM: &[u8] = include_bytes!("fixtures/recompiler/score-aarch64.text");
const PPC: &[u8] = include_bytes!("fixtures/recompiler/score-ppc64.text");

fn cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_holo"))
}

fn program(verb: &str, input: &Path) -> Command {
    let mut command = cmd();
    command.args(["reverse", "program", verb]).arg(input);
    command
}

fn execute(command: &mut Command) -> String {
    let result = command.output().unwrap();
    assert!(
        result.status.success(),
        "{command:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

fn fail(command: &mut Command) -> Output {
    let result = command.output().unwrap();
    assert!(
        !result.status.success(),
        "{command:?} unexpectedly succeeded"
    );
    result
}

fn put(target: &mut [u8], offset: usize, value: &[u8]) {
    target[offset..offset + value.len()].copy_from_slice(value);
}

fn write(dir: &Path, name: &str, data: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, data).unwrap();
    path
}

fn ppc_elf() -> Vec<u8> {
    let mut bytes = vec![0; 0x100 + PPC.len()];
    put(&mut bytes, 0, b"\x7fELF\x02\x02\x01");
    put(&mut bytes, 16, &[0, 2, 0, 21, 0, 0, 0, 1]);
    put(&mut bytes, 24, &0x10000u64.to_be_bytes());
    put(&mut bytes, 32, &64u64.to_be_bytes());
    put(&mut bytes, 52, &[0, 64, 0, 56, 0, 1, 0, 0, 0, 0, 0, 0]);
    put(&mut bytes, 64, &[0, 0, 0, 1, 0, 0, 0, 5]);
    put(&mut bytes, 72, &0x100u64.to_be_bytes());
    put(&mut bytes, 80, &0x10000u64.to_be_bytes());
    put(&mut bytes, 96, &(PPC.len() as u64).to_be_bytes());
    put(&mut bytes, 104, &(PPC.len() as u64).to_be_bytes());
    put(&mut bytes, 112, &16u64.to_be_bytes());
    put(&mut bytes, 0x100, PPC);
    bytes
}

fn arm_nro(text: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0; 0x80 + text.len()];
    let len = bytes.len() as u32;
    put(&mut bytes, 0x10, b"NRO0");
    put(&mut bytes, 0x18, &len.to_le_bytes());
    put(&mut bytes, 0x24, &len.to_le_bytes());
    put(&mut bytes, 0x80, text);
    bytes
}

#[test]
fn discovers_blocks_calls_and_indirect_entries_in_complete_programs() {
    let dir = tempfile::tempdir().unwrap();
    let ppu = write(dir.path(), "ppu.elf", &ppc_elf());
    let switch = write(dir.path(), "switch.nro", &arm_nro(ARM));
    for (file, arch, start, target, ops) in [
        (&ppu, "PowerPC64", "0x10000", "0x10100", 36),
        (&switch, "AArch64", "0x80", "0x180", 28),
    ] {
        let json = execute(program("plan", file).args([
            "--address",
            start,
            "--target-address",
            target,
            "--json",
        ]));
        let report: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(report["architecture"], arch);
        assert_eq!(report["instructions"], ops);
        assert_eq!(report["blocks"], 8);
        assert_eq!(report["direct_calls"], 1);
        assert_eq!(report["indirect_calls"], 1);
        assert_eq!(report["functions"].as_array().unwrap().len(), 3);
        let json =
            execute(program("ir", file).args(["--address", start, "--target-address", target]));
        let ir: Value = serde_json::from_str(&json).unwrap();
        let instructions = ir["instructions"].as_array().unwrap();
        for kind in ["transfer", "branch", "jump", "float", "return"] {
            assert!(
                instructions
                    .iter()
                    .any(|row| row["op"]["operation"] == kind)
            );
        }
        assert!(
            instructions
                .iter()
                .all(|row| row["address"].is_number() && row["encoding"].is_number())
        );
    }

    let archive = dir.path().join("games.holo");
    execute(cmd().arg("pack").arg(&switch).arg(&archive));
    let c = execute(program("source", &archive).args([
        "--entry",
        "switch.nro",
        "--address",
        "0x80",
        "--target-address",
        "0x180",
    ]));
    assert!(c.contains("holo_recompiled_program"));
    assert!(c.contains("holo_stack_offset"));
    assert!(c.contains("HOLO_ADDRESS"));
}

#[test]
fn refuses_unknown_code_and_outside_edges_before_creating_an_artifact() {
    let dir = tempfile::tempdir().unwrap();
    let svc = write(
        dir.path(),
        "unsupported.nro",
        &arm_nro(&0xd400_0001_u32.to_le_bytes()),
    );
    let dest = dir.path().join("unwritten.c");
    let problem = fail(
        program("source", &svc)
            .arg(&dest)
            .args(["--address", "0x80"]),
    );
    assert!(String::from_utf8_lossy(&problem.stderr).contains("opcode 0xd4000001 at 0x80"));
    assert!(!dest.exists());
    let branch = write(
        dir.path(),
        "outside.nro",
        &arm_nro(&0x1400_0400_u32.to_le_bytes()),
    );
    let problem = fail(program("plan", &branch).args(["--address", "0x80"]));
    assert!(String::from_utf8_lossy(&problem.stderr).contains("cannot follow executable address"));
    let good = write(dir.path(), "good.nro", &arm_nro(ARM));
    fail(program("plan", &good).args(["--address", "0x81"]));
    fail(program("plan", &good).args(["--address", "0x80", "--target-address", "0x10"]));
}

fn build(
    input: &Path,
    output: &Path,
    compiler: &std::ffi::OsStr,
    start: &str,
    target: Option<&str>,
) {
    let mut command = program("build", input);
    command
        .arg(output)
        .args(["--address", start, "--compiler"])
        .arg(compiler);
    if let Some(target) = target {
        command.args(["--target-address", target]);
    }
    execute(&mut command);
}

#[test]
#[ignore = "requires a host compiler selected with HOLO_TEST_CC"]
fn executes_both_native_programs_and_checks_runtime_faults() {
    let compiler =
        std::env::var_os("HOLO_TEST_CC").expect("set HOLO_TEST_CC to a configured clang or cl.exe");
    let dir = tempfile::tempdir().unwrap();
    let ppu = write(dir.path(), "ppu.elf", &ppc_elf());
    let switch = write(dir.path(), "switch.nro", &arm_nro(ARM));
    let archive = dir.path().join("games.holo");
    execute(cmd().arg("pack").arg(&switch).arg(&archive));

    let exe = |name| {
        dir.path()
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
    };
    let arm_exe = exe("arm");
    execute(
        program("build", &archive)
            .arg(&arm_exe)
            .args([
                "--entry",
                "switch.nro",
                "--address",
                "0x80",
                "--target-address",
                "0x180",
                "--compiler",
            ])
            .arg(&compiler),
    );
    let ppc_exe = exe("ppc");
    build(&ppu, &ppc_exe, &compiler, "0x10000", Some("0x10100"));
    let mut cases = vec![
        (0u64, 0.0f64),
        (1, 1.0),
        (7, 3.5),
        (100, -19.75),
        (250, 0.125),
    ];
    let mut seed = 0xaa32_0569_u32;
    for _ in 0..48 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        cases.push((u64::from(seed >> 24), f64::from(seed as i32 % 8192) / 64.0));
    }
    for (turns, input) in cases {
        let score = turns * (turns + 1) / 2 + turns * 7;
        let expected = ((input + input) * input).to_bits() ^ score;
        for output in [&arm_exe, &ppc_exe] {
            let result = execute(
                Command::new(output)
                    .arg(turns.to_string())
                    .arg(input.to_bits().to_string()),
            );
            assert!(
                result.starts_with(&format!("result={expected} steps=")),
                "{output:?}: {result}"
            );
        }
    }

    let nan = fail(Command::new(&arm_exe).args(["1", "0x7ff8000000000000"]));
    assert_eq!(nan.status.code(), Some(5));
    let unresolved = exe("unresolved");
    build(&switch, &unresolved, &compiler, "0x80", None);
    assert_eq!(fail(&mut Command::new(unresolved)).status.code(), Some(3));

    let load = [0xf940_0020_u32, 0xd65f_03c0]; // ldr x0, [x1]; ret
    let bytes: Vec<_> = load.into_iter().flat_map(u32::to_le_bytes).collect();
    let bad_load = write(dir.path(), "bad-load.nro", &arm_nro(&bytes));
    let bad_exe = exe("bad-load");
    build(&bad_load, &bad_exe, &compiler, "0x80", None);
    assert_eq!(
        fail(Command::new(&bad_exe).args(["0", "0"])).status.code(),
        Some(2)
    );
    assert_eq!(
        fail(Command::new(&bad_exe).args(["0", "0x7fff0001"]))
            .status
            .code(),
        Some(2)
    );

    let infinite = write(
        dir.path(),
        "infinite.nro",
        &arm_nro(&0x1400_0000_u32.to_le_bytes()),
    );
    let forever = exe("infinite");
    build(&infinite, &forever, &compiler, "0x80", None);
    assert_eq!(fail(&mut Command::new(forever)).status.code(), Some(4));
}

#[test]
#[ignore = "requires Clang selected with HOLO_TEST_CLANG"]
fn exports_llvm_that_can_be_linked_and_executed() {
    let clang = std::env::var_os("HOLO_TEST_CLANG").expect("set HOLO_TEST_CLANG to clang");
    let dir = tempfile::tempdir().unwrap();
    let guest = write(dir.path(), "switch.nro", &arm_nro(ARM));
    let ir = dir.path().join("guest.ll");
    let executable = dir
        .path()
        .join(format!("from_ir{}", std::env::consts::EXE_SUFFIX));
    execute(
        program("llvm", &guest)
            .arg(&ir)
            .args([
                "--address",
                "0x80",
                "--target-address",
                "0x180",
                "--compiler",
            ])
            .arg(&clang),
    );
    let ir_text = fs::read_to_string(&ir).unwrap();
    assert!(ir_text.contains("target triple") && ir_text.contains("@holo_recompiled_program("));
    execute(Command::new(clang).arg(&ir).arg("-o").arg(&executable));
    let expected = 24.5f64.to_bits() ^ 77;
    let actual = execute(Command::new(executable).args(["7", "0x400c000000000000"]));
    assert!(actual.starts_with(&format!("result={expected} steps=")));
}
