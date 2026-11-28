use std::env;
use std::fs::{self, File};
use std::path::PathBuf;

use super::corpus::{self, Split};
use super::io;
use crate::archive::{Archive, GroupState, pack_path};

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
        let original = input
            .join(format!("stage5-{producer}"))
            .join("stage5-v1.holo");
        let mut archive = Archive::open(File::open(&original)?)?;
        assert_eq!(archive.verify()?.state(), GroupState::Intact);
        let output = temp.path().join(producer);
        archive.extract(&output)?;
        for sample in samples.iter().filter(|row| row.record.split == Split::Test) {
            assert_eq!(fs::read(output.join(&sample.record.name))?, sample.data);
        }
        println!(
            "{}/{} restored {producer} archive",
            env::consts::OS,
            env::consts::ARCH
        );
    }
    Ok(())
}
