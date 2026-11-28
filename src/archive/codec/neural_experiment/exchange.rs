use std::env;
use std::fs::{self, File};
use std::path::PathBuf;

use super::corpus::{self, Split};
use super::io;
use crate::archive::{Archive, GroupState, PackOptions, pack_path, pack_path_with_options};

fn directory(variable: &str) -> io::Result<PathBuf> {
    env::var_os(variable)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other(format!("set {variable}")))
}

#[test]
#[ignore = "write a native HOLO archive for other operating systems"]
fn stage5_export_exchange() -> io::Result<()> {
    let output = directory("HOLO_STAGE5_EXPORT")?;
    fs::create_dir_all(&output)?;
    let samples = corpus::material()?;
    corpus::verify_manifest(&samples)?;
    let temp = tempfile::tempdir()?;
    let input = temp.path().join("corpus");
    corpus::write_split(&samples, Split::Test, &input)?;
    let stats = pack_path(&input, &output.join("stage5-v1.holo"))?;
    let structured = pack_path_with_options(
        &input,
        &output.join("stage5-structured-v1.holo"),
        PackOptions {
            structured: true,
            ..PackOptions::default()
        },
    )?;
    assert!(structured.routing.columnar > 0);
    let irregular_input = temp.path().join("irregular.jsonl");
    let fixture = super::structured::schema_fixture();
    fs::write(&irregular_input, fixture)?;
    let irregular = pack_path_with_options(
        &irregular_input,
        &output.join("stage5-drift-v1.holo"),
        PackOptions {
            structured: true,
            ..PackOptions::default()
        },
    )?;
    assert!(irregular.routing.columnar_drift > 0);
    let semantic_input = temp.path().join("backup.txt");
    fs::write(&semantic_input, "Cópias de segurança com restauração.")?;
    let plain = temp.path().join("plain.holo");
    pack_path(&semantic_input, &plain)?;
    let mut archive = Archive::open(File::open(plain)?)?;
    assert_eq!(
        archive.write_semantic_index(&output.join("stage6-indexed-v1.holo"))?,
        1
    );
    println!(
        "Exported {} B from {}/{}",
        stats.archive_bytes,
        env::consts::OS,
        env::consts::ARCH
    );
    Ok(())
}

#[test]
#[ignore = "import the archives produced by each native runner"]
fn stage5_import_exchange() -> io::Result<()> {
    let input = directory("HOLO_STAGE5_IMPORT")?;
    let samples = corpus::material()?;
    corpus::verify_manifest(&samples)?;
    let temp = tempfile::tempdir()?;
    for producer in ["windows", "linux", "macos-arm"] {
        for variant in ["stage5-v1.holo", "stage5-structured-v1.holo"] {
            let original = input.join(format!("stage5-{producer}")).join(variant);
            let mut archive = Archive::open(File::open(&original)?)?;
            assert_eq!(archive.verify()?.state(), GroupState::Intact);
            let output = temp.path().join(format!("{producer}-{variant}"));
            archive.extract(&output)?;
            for sample in samples.iter().filter(|row| row.record.split == Split::Test) {
                assert_eq!(fs::read(output.join(&sample.record.name))?, sample.data);
            }
            println!(
                "{}/{} restored {producer} {variant}",
                env::consts::OS,
                env::consts::ARCH
            );
        }
        let indexed = input
            .join(format!("stage5-{producer}"))
            .join("stage6-indexed-v1.holo");
        let mut archive = Archive::open(File::open(indexed)?)?;
        assert_eq!(archive.verify()?.state(), GroupState::Intact);
        let hits = archive.search_semantic("backup recovery")?.unwrap();
        assert_eq!(hits[0].path, "backup.txt");
        let mut text = vec![0; hits[0].length];
        let offset = hits[0].offset;
        let read = archive.read_range("backup.txt", offset, &mut text)?;
        assert_eq!(
            &text[..read],
            "Cópias de segurança com restauração.".as_bytes()
        );
        let original = input
            .join(format!("stage5-{producer}"))
            .join("stage5-drift-v1.holo");
        let mut archive = Archive::open(File::open(original)?)?;
        assert_eq!(archive.verify()?.state(), GroupState::Intact);
        let output = temp.path().join(format!("{producer}-drift.jsonl"));
        archive.extract(&output)?;
        assert_eq!(
            fs::read(output)?,
            super::structured::schema_fixture().into_bytes()
        );
    }
    Ok(())
}
