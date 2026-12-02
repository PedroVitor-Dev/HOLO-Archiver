use std::fs;
use std::io::{self, Cursor};
use std::path::Path;

use super::{HEADER_LEN, MAGIC};
use crate::archive::{
    Archive, Container, GroupState, PackOptions, PackStats, Protection, pack_path_with_options,
};

fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut state = seed | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as u8
        })
        .collect()
}

fn text(lines: usize, salt: &str) -> Vec<u8> {
    (0..lines)
        .map(|line| format!("linha {line} do relatório {salt}, total {}\n", line * 7))
        .collect::<String>()
        .into_bytes()
}

fn pack(input: &Path, output: &Path, protection: Protection) -> io::Result<PackStats> {
    pack_path_with_options(
        input,
        output,
        PackOptions {
            structured: true,
            container: Container::V07(protection),
            ..PackOptions::default()
        },
    )
}

fn sample(root: &Path) -> io::Result<()> {
    fs::create_dir_all(root.join("docs/vazia"))?;
    fs::write(root.join("docs/notas.txt"), text(4000, "anual"))?;
    fs::write(root.join("docs/copia.txt"), text(4000, "anual"))?;
    fs::write(root.join("docs/zero.txt"), [])?;
    fs::write(root.join("midia.bin"), noise(3, 3 << 20))?;
    Ok(())
}

fn same_tree(left: &Path, right: &Path) -> io::Result<()> {
    for name in [
        "docs/notas.txt",
        "docs/copia.txt",
        "docs/zero.txt",
        "midia.bin",
    ] {
        assert_eq!(
            fs::read(left.join(name))?,
            fs::read(right.join(name))?,
            "{name}"
        );
    }
    assert!(right.join("docs/vazia").is_dir());
    Ok(())
}

#[test]
fn reuses_only_repairs_for_exact_source_bytes_and_intact_symbols() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let input = temp.path().join("sample.bin");
    fs::write(&input, noise(1, 32 * 1024))?;
    let output = temp.path().join("sample.holo");
    pack(&input, &output, Protection::Normal)?;
    let archive = Archive::open(fs::File::open(&output)?)?;
    let layout = archive.split.as_ref().unwrap();
    let span = &layout.regions.groups[0];
    let mut stored = fs::read(&output)?;
    let source = stored[span.source.clone()].to_vec();
    let mut digests = Vec::new();
    for symbol in source.chunks(super::SYMBOL) {
        digests.extend_from_slice(&super::symbol_digest(symbol));
    }
    let mut reuse =
        super::ReusableRepairs::new(layout, fs::File::open(&output)?, stored.len() as u64);
    let (_, parity) = reuse
        .find(&source, &digests)?
        .expect("reuse intact repairs");
    assert_eq!(parity, stored[span.parity.clone()]);

    let mut modified = source.clone();
    modified[0] ^= 1;
    assert!(reuse.find(&modified, &digests)?.is_none());

    drop(reuse);
    stored[span.parity.start] ^= 1;
    let damaged = temp.path().join("damaged.holo");
    fs::write(&damaged, &stored)?;
    let mut reuse =
        super::ReusableRepairs::new(layout, fs::File::open(damaged)?, stored.len() as u64);
    assert!(reuse.find(&source, &digests)?.is_none());
    Ok(())
}

#[test]
fn round_trips_every_protection_level() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let input = temp.path().join("entrada");
    sample(&input)?;
    let mut sizes = Vec::new();
    for protection in [Protection::None, Protection::Normal, Protection::High] {
        let output = temp.path().join(format!("{}.holo", protection.name()));
        let stats = pack(&input, &output, protection)?;
        let bytes = fs::read(&output)?;
        assert!(bytes.starts_with(MAGIC));
        assert_eq!(stats.archive_bytes, bytes.len() as u64);
        let mut archive = Archive::open(Cursor::new(bytes.clone()))?;
        assert_eq!(archive.format_version(), 7);
        assert_eq!(archive.protection(), Some(protection));
        assert_eq!(archive.entries().count(), 6);
        assert_eq!(archive.verify()?.state(), GroupState::Intact);
        let restored = temp.path().join(format!("saida-{}", protection.name()));
        archive.extract_directory(&restored)?;
        same_tree(&input, &restored)?;
        let mut preview = [0; 9];
        archive.read_range("docs/notas.txt", 0, &mut preview)?;
        assert_eq!(&preview, b"linha 0 d");
        sizes.push(bytes.len());
    }
    assert!(sizes[0] < sizes[1] && sizes[1] < sizes[2]);
    Ok(())
}

#[test]
fn incompressible_data_grows_by_the_chosen_level() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let input = temp.path().join("video.mp4");
    let original = 6 << 20;
    fs::write(&input, noise(9, original))?;
    for (protection, limit) in [
        (Protection::None, 1.03),
        (Protection::Normal, 1.14),
        (Protection::High, 1.38),
    ] {
        let output = temp.path().join(format!("{}.holo", protection.name()));
        let stats = pack(&input, &output, protection)?;
        let ratio = stats.archive_bytes as f64 / original as f64;
        assert!(ratio < limit, "{}: {ratio}", protection.name());
    }
    Ok(())
}

#[test]
fn repairs_damage_and_writes_an_intact_copy() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let input = temp.path().join("entrada");
    sample(&input)?;
    let output = temp.path().join("normal.holo");
    pack(&input, &output, Protection::Normal)?;
    let mut bytes = fs::read(&output)?;
    let start = HEADER_LEN + 300 * 1024;
    for byte in &mut bytes[start..start + 4096] {
        *byte ^= 0x5a;
    }
    let damaged = temp.path().join("danificado.holo");
    fs::write(&damaged, &bytes)?;
    let mut archive = Archive::open(fs::File::open(&damaged)?)?;
    let report = archive.verify()?;
    assert_eq!(report.state(), GroupState::Recovered);
    assert!(
        report
            .files
            .iter()
            .all(|file| file.state != GroupState::Missing)
    );
    let restored = temp.path().join("restaurado");
    archive.extract_directory(&restored)?;
    same_tree(&input, &restored)?;
    let healed = temp.path().join("reparado.holo");
    archive.heal(&healed)?;
    let mut healed = Archive::open(fs::File::open(&healed)?)?;
    assert_eq!(healed.protection(), Some(Protection::Normal));
    assert_eq!(healed.verify()?.state(), GroupState::Intact);
    Ok(())
}

#[test]
fn without_protection_damage_is_detected_and_salvage_keeps_the_rest() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let input = temp.path().join("entrada");
    sample(&input)?;
    let output = temp.path().join("none.holo");
    pack(&input, &output, Protection::None)?;
    let archive_bytes = fs::read(&output)?;
    let mut archive = Archive::open(Cursor::new(archive_bytes.clone()))?;
    let report = archive.verify()?;
    assert_eq!(report.state(), GroupState::Intact);
    // The text files are small, so this lands inside the media file.
    let mut bytes = archive_bytes;
    let media = HEADER_LEN + (2 << 20) + 1000;
    bytes[media] ^= 0xff;
    let mut archive = Archive::open(Cursor::new(bytes))?;
    let report = archive.verify()?;
    assert_eq!(report.state(), GroupState::Missing);
    let missing: Vec<_> = report
        .files
        .iter()
        .filter(|file| file.state == GroupState::Missing)
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(missing, ["midia.bin"]);
    let salvaged = temp.path().join("resgate");
    let salvage = archive.salvage(&salvaged)?;
    assert!(salvage.exported >= 1 && !salvage.missing.is_empty());
    Ok(())
}

#[test]
fn opens_without_the_header_and_metadata_copy_a() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let input = temp.path().join("entrada");
    sample(&input)?;
    let output = temp.path().join("normal.holo");
    pack(&input, &output, Protection::Normal)?;
    let mut bytes = fs::read(&output)?;
    let copy_a = u64::from_le_bytes(bytes[8..16].try_into().unwrap()) as usize;
    bytes[..HEADER_LEN].fill(0);
    bytes[copy_a..copy_a + 4 * 1024].fill(0);
    let mut archive = Archive::open(Cursor::new(bytes))?;
    let report = archive.verify()?;
    assert_ne!(report.state(), GroupState::Missing);
    let restored = temp.path().join("saida");
    archive.extract_directory(&restored)?;
    same_tree(&input, &restored)
}

#[test]
fn reads_an_archive_shifted_by_a_prefix() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let input = temp.path().join("entrada");
    sample(&input)?;
    let output = temp.path().join("high.holo");
    pack(&input, &output, Protection::High)?;
    let mut bytes = vec![7; 100];
    bytes.extend(fs::read(&output)?);
    let mut archive = Archive::open(Cursor::new(bytes))?;
    assert_eq!(archive.verify()?.state(), GroupState::Recovered);
    let restored = temp.path().join("saida");
    archive.extract_directory(&restored)?;
    same_tree(&input, &restored)
}

#[test]
fn stores_versions_as_deltas() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let input = temp.path().join("versoes");
    fs::create_dir(&input)?;
    let base = text(20_000, "base");
    for version in 0..6 {
        let mut edited = base.clone();
        let at = 100_000 + version * 37_000;
        edited.splice(at..at, format!("revisão {version}\n").into_bytes());
        fs::write(input.join(format!("v{version}.txt")), &edited)?;
    }
    let output = temp.path().join("versoes.holo");
    let stats = pack(&input, &output, Protection::Normal)?;
    assert!(stats.delta > 0, "no delta chunks");
    let mut archive = Archive::open(fs::File::open(&output)?)?;
    assert_eq!(archive.verify()?.state(), GroupState::Intact);
    let restored = temp.path().join("saida");
    archive.extract_directory(&restored)?;
    for version in 0..6 {
        let name = format!("v{version}.txt");
        assert_eq!(
            fs::read(input.join(&name))?,
            fs::read(restored.join(&name))?
        );
    }
    Ok(())
}

#[test]
fn keeps_a_semantic_index_and_its_repair() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let input = temp.path().join("entrada");
    fs::create_dir(&input)?;
    fs::write(
        input.join("backup.txt"),
        "Cópias de segurança com restauração testada.\n",
    )?;
    fs::write(
        input.join("receita.txt"),
        "Bolo de cenoura com cobertura de chocolate.\n",
    )?;
    let output = temp.path().join("plain.holo");
    pack(&input, &output, Protection::Normal)?;
    let indexed = temp.path().join("indexed.holo");
    Archive::open(fs::File::open(&output)?)?.write_semantic_index(&indexed)?;
    let mut archive = Archive::open(fs::File::open(&indexed)?)?;
    assert_eq!(archive.format_version(), 7);
    assert!(archive.has_semantic_index());
    assert_eq!(archive.verify()?.state(), GroupState::Intact);
    let hits = archive
        .search_semantic("backup recovery")?
        .expect("index available");
    assert_eq!(hits.first().map(|hit| hit.path), Some("backup.txt"));
    let healed = temp.path().join("healed.holo");
    archive.heal(&healed)?;
    assert!(Archive::open(fs::File::open(&healed)?)?.has_semantic_index());
    Ok(())
}
