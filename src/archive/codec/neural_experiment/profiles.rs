use std::fs::{self, File};
use std::path::Path;

use super::*;
use crate::archive::Archive;
use crate::archive::writer::pack_at_level;

fn repository_sample(output: &Path) -> io::Result<Vec<(&'static str, Vec<u8>)>> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"));
    fs::create_dir(output)?;
    [
        "LICENSE",
        "src/main.rs",
        "src/lib.rs",
        "src/archive/manifest.rs",
        "src/archive/protection.rs",
        "docs/format-v0.3.md",
        "docs/format-v0.4.md",
    ]
    .into_iter()
    .map(|relative| {
        let data = fs::read(directory.join(relative))?;
        let output = output.join(relative);
        fs::create_dir_all(output.parent().unwrap())?;
        fs::write(output, &data)?;
        Ok((relative, data))
    })
    .collect()
}

#[test]
#[ignore = "compare Zstd profiles in end-to-end HOLO files"]
fn measure_zstd_profiles_end_to_end() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    for name in ["mixed", "repo"] {
        let input = temp.path().join(name);
        let samples = if name == "mixed" {
            super::shared::corpus(&input)?
        } else {
            repository_sample(&input)?
        };
        let mut digest = blake3::Hasher::new();
        for (path, data) in &samples {
            digest.update(path.as_bytes());
            digest.update(&[0]);
            digest.update(blake3::hash(data).as_bytes());
        }
        println!(
            "{name}: {} B, corpus {}",
            samples.iter().map(|(_, data)| data.len()).sum::<usize>(),
            digest.finalize()
        );
        for level in [3, 6] {
            let mut pack = Vec::new();
            let mut unpack = Vec::new();
            let mut bytes = (0, 0);
            for run in 0..7 {
                let path = temp.path().join(format!("{name}-{level}-{run}.holo"));
                let output = temp.path().join(format!("{name}-{level}-{run}"));
                let start = Instant::now();
                let stats = pack_at_level(&input, &path, None, level)?;
                pack.push(start.elapsed().as_secs_f64() * 1000.0);
                bytes = (stats.stored_bytes, stats.archive_bytes);
                let start = Instant::now();
                Archive::open(File::open(&path)?)?.extract(&output)?;
                unpack.push(start.elapsed().as_secs_f64() * 1000.0);
                for (name, data) in &samples {
                    assert_eq!(fs::read(output.join(name))?, *data);
                }
            }
            pack.sort_by(f64::total_cmp);
            unpack.sort_by(f64::total_cmp);
            println!(
                "Zstd {level}: payload {} B, archive {} B, pack {:.2}/{:.2} ms, unpack {:.2}/{:.2} ms",
                bytes.0, bytes.1, pack[3], pack[6], unpack[3], unpack[6]
            );
        }
    }
    Ok(())
}
