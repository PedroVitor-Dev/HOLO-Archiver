use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::path::Path;
use std::process::Command;

use super::corpus::{self, Sample, Split};
use super::*;
use crate::archive::{Archive, PackOptions, pack_path, pack_path_with_options};

type Conversion<'a> = dyn Fn(&Path, &Path) -> io::Result<()> + 'a;

fn time_archives(
    name: &str,
    root: &Path,
    split: Split,
    samples: &[Sample],
    archive: &Conversion<'_>,
    restore: &Conversion<'_>,
) -> io::Result<()> {
    let directory = root.join(name);
    fs::create_dir(&directory)?;
    let input = directory.join("input");
    corpus::write_split(samples, split, &input)?;
    let mut packing = Vec::new();
    let mut unpacking = Vec::new();
    let mut sizes = Vec::new();
    for run in 0..5 {
        let path = directory.join(format!("{run}.{name}"));
        let output = directory.join(format!("out-{run}"));
        let started = Instant::now();
        archive(&input, &path)?;
        packing.push(started.elapsed().as_secs_f64() * 1000.0);
        sizes.push(fs::metadata(&path)?.len());
        let started = Instant::now();
        restore(&path, &output)?;
        unpacking.push(started.elapsed().as_secs_f64() * 1000.0);
        for sample in samples.iter().filter(|item| item.record.split == split) {
            assert_eq!(fs::read(output.join(&sample.record.name))?, sample.data);
        }
    }
    packing.sort_by(f64::total_cmp);
    unpacking.sort_by(f64::total_cmp);
    sizes.sort_unstable();
    if name.starts_with("holo") {
        assert_eq!(sizes[0], sizes[4]);
    }
    println!(
        "{name:15} {:8} B ({}..{}) | pack {:.2}/{:.2} ms | unpack {:.2}/{:.2} ms",
        sizes[2], sizes[0], sizes[4], packing[2], packing[4], unpacking[2], unpacking[4]
    );
    Ok(())
}

fn invoke(binary: &OsStr, directory: Option<&Path>, args: &[OsString]) -> io::Result<()> {
    let mut command = Command::new(binary);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    if let Some(directory) = directory {
        command.current_dir(directory);
    }
    let output = command.args(args).output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "external compressor failed: {:?}; {} {}",
            args,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    Ok(())
}

#[test]
#[ignore = "compare complete archives on the frozen Stage 5 corpus"]
fn stage5_archive_benchmarks() -> io::Result<()> {
    let samples = corpus::material()?;
    corpus::verify_manifest(&samples)?;
    let root = tempfile::tempdir()?;
    for split in [Split::Test, Split::OutOfDomain] {
        let directory = root.path().join(split.name());
        fs::create_dir(&directory)?;
        let size: usize = samples
            .iter()
            .filter(|sample| sample.record.split == split)
            .map(|sample| sample.data.len())
            .sum();
        println!("--- {}: raw baseline {size} B", split.name());
        time_archives(
            "holo",
            &directory,
            split,
            &samples,
            &|input, path| pack_path(input, path).map(|_| ()),
            &|path, output| Archive::open(File::open(path)?)?.extract(output),
        )?;
        time_archives(
            "holo-structured",
            &directory,
            split,
            &samples,
            &|input, path| {
                let stats = pack_path_with_options(
                    input,
                    path,
                    PackOptions {
                        structured: true,
                        ..PackOptions::default()
                    },
                )?;
                assert!(stats.routing.columnar > 0);
                Ok(())
            },
            &|path, output| Archive::open(File::open(path)?)?.extract(output),
        )?;
        if let Some(rar) = env::var_os("HOLO_BENCH_RAR") {
            for (name, level, recovery, solid) in [
                ("rar3", "-m3", false, false),
                ("rar5", "-m5", false, false),
                ("rar5rr10", "-m5", true, false),
                ("rar5solid", "-m5", false, true),
                ("rar5solidrr10", "-m5", true, true),
            ] {
                time_archives(
                    name,
                    &directory,
                    split,
                    &samples,
                    &|input, path| {
                        let mut args: Vec<OsString> =
                            ["a", "-cfg-", "-ma5", "-mt1", "-idq", "-r", level]
                                .into_iter()
                                .map(Into::into)
                                .collect();
                        args.push(if solid { "-s".into() } else { "-s-".into() });
                        args.push("-md4m".into());
                        if recovery {
                            args.push("-rr10".into());
                        }
                        args.extend([path.as_os_str().to_owned(), "*".into()]);
                        invoke(&rar, Some(input), &args)
                    },
                    &|path, output| {
                        let mut destination = output.as_os_str().to_owned();
                        destination.push(std::path::MAIN_SEPARATOR_STR);
                        invoke(
                            &rar,
                            None,
                            &[
                                "x".into(),
                                "-cfg-".into(),
                                "-idq".into(),
                                "-o-".into(),
                                "-mt1".into(),
                                path.as_os_str().to_owned(),
                                destination,
                            ],
                        )
                    },
                )?;
            }
        }
        if let Some(seven) = env::var_os("HOLO_BENCH_7ZIP") {
            time_archives(
                "seven9",
                &directory,
                split,
                &samples,
                &|input, path| {
                    invoke(
                        &seven,
                        Some(input),
                        &[
                            "a".into(),
                            "-t7z".into(),
                            "-mx=9".into(),
                            "-mmt=1".into(),
                            "-bd".into(),
                            path.as_os_str().to_owned(),
                            "*".into(),
                        ],
                    )
                },
                &|path, output| {
                    let mut destination = OsString::from("-o");
                    destination.push(output);
                    invoke(
                        &seven,
                        None,
                        &[
                            "x".into(),
                            "-bd".into(),
                            "-y".into(),
                            destination,
                            path.as_os_str().to_owned(),
                        ],
                    )
                },
            )?;
        }
    }
    Ok(())
}
