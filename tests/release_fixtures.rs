use std::io::{self, Cursor};

use holo_archiver::archive::{Archive, GroupState};

const EMPTY: &[u8] = include_bytes!("../benchmarks/stage9/v1/empty-v05.holo");
const INDEXED: &[u8] = include_bytes!("../benchmarks/stage9/v1/indexed-v06.holo");
const INDEXED_V07: &[u8] = include_bytes!("../benchmarks/stage9/v1/indexed-v07.holo");
const TEXT: &str = "Cópias de segurança com restauração.\n";

#[test]
fn reference_archives_are_readable_and_recoverable() -> io::Result<()> {
    let mut empty = Archive::open(Cursor::new(EMPTY))?;
    assert_eq!(empty.verify()?.state(), GroupState::Intact);
    assert_eq!(empty.read_range("empty.txt", 0, &mut [0; 1])?, 0);

    let mut damaged = INDEXED.to_vec();
    damaged[10] ^= 1;
    // In 0.7, byte 40 is in the source region, past the 32-byte header.
    let mut damaged_v07 = INDEXED_V07.to_vec();
    damaged_v07[40] ^= 1;
    for (bytes, state) in [
        (INDEXED, GroupState::Intact),
        (&damaged, GroupState::Recovered),
        (INDEXED_V07, GroupState::Intact),
        (&damaged_v07, GroupState::Recovered),
    ] {
        let mut archive = Archive::open(Cursor::new(bytes))?;
        assert_eq!(archive.verify()?.state(), state);
        let hits = archive.search_semantic("backup recovery")?.unwrap();
        assert_eq!(
            hits.iter().map(|hit| hit.path).collect::<Vec<_>>(),
            ["docs/backup.txt", "docs/copy.txt"]
        );
        let temp = tempfile::tempdir()?;
        let output = temp.path().join("restored");
        archive.extract(&output)?;
        assert!(output.join("empty").is_dir());
        for name in ["docs/backup.txt", "docs/copy.txt"] {
            assert_eq!(std::fs::read(output.join(name))?, TEXT.as_bytes());
        }
    }
    Ok(())
}

#[test]
fn a_validly_protected_unknown_version_is_rejected() -> io::Result<()> {
    let footer_bytes = holo_archiver::pack(&[0; 50])?.len();
    let offset = EMPTY.len() - footer_bytes;
    let mut footer = holo_archiver::unpack(&EMPTY[offset..])?;
    footer[5] = 0x7f;
    let mut archive = EMPTY[..offset].to_vec();
    archive[5] = 0x7f;
    archive.extend(holo_archiver::pack(&footer)?);
    assert!(Archive::open(Cursor::new(archive)).is_err());
    Ok(())
}
