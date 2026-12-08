use super::*;
use crate::archive::{Container, PackOptions, Protection, pack_path_with_options};

/// A folder with repeated, similar and random files, an empty file and an empty folder.
fn source(root: &Path) -> io::Result<PathBuf> {
    let source = root.join("origem");
    fs::create_dir_all(source.join("pasta/vazia"))?;
    fs::create_dir_all(source.join("dados"))?;
    let mut state = 11u32;
    let mut random = |length: usize| {
        (0..length)
            .map(|_| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (state >> 24) as u8
            })
            .collect::<Vec<u8>>()
    };
    let big = random(3 << 20);
    fs::write(source.join("dados/grande.bin"), &big)?;
    // A near copy makes delta chunks, an exact copy deduplicated ones.
    let mut similar = big.clone();
    for index in (0..similar.len()).step_by(70_000) {
        similar[index] ^= 0x5a;
    }
    fs::write(source.join("dados/parecido.bin"), &similar)?;
    fs::write(source.join("dados/copia.bin"), &big)?;
    let text: String = (0..20_000)
        .map(|line| format!("linha {line} de texto\n"))
        .collect();
    fs::write(source.join("pasta/texto.txt"), text)?;
    fs::write(source.join("pasta/vazio.txt"), b"")?;
    fs::write(source.join("ação.txt"), "acentos")?;
    Ok(source)
}

fn pack(root: &Path, container: Container) -> io::Result<(PathBuf, PathBuf)> {
    let source = source(root)?;
    let archive = root.join("dados.holo");
    let options = PackOptions {
        container,
        ..PackOptions::default()
    };
    pack_path_with_options(&source, &archive, options)?;
    Ok((source, archive))
}

/// Every file and folder under `root`, with the content of files.
fn tree(root: &Path) -> io::Result<Vec<(String, Option<Vec<u8>>)>> {
    let mut items = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for item in fs::read_dir(&folder)? {
            let path = item?.path();
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                items.push((name, None));
                stack.push(path);
            } else {
                items.push((name, Some(fs::read(&path)?)));
            }
        }
    }
    items.sort();
    Ok(items)
}

fn options() -> ConsumeOptions<'static> {
    ConsumeOptions {
        dictionaries: None,
        discard_snapshots: false,
    }
}

#[test]
fn extracts_every_file_and_removes_the_archive() -> io::Result<()> {
    for container in [
        Container::V07(Protection::Normal),
        Container::V08(Protection::Normal),
    ] {
        let root = tempfile::tempdir()?;
        let (source, archive) = pack(root.path(), container)?;
        let destination = root.path().join("saida");
        let space = space(&archive, &destination, None)?;
        assert!(space.same_volume);
        assert!(space.consume - OVERHEAD < space.keep, "{space:?}");
        unpack_consuming(&archive, &destination, &options())?;
        assert_eq!(tree(&destination)?, tree(&source)?);
        assert!(!archive.exists());
        assert!(!journal_path(&archive).exists());
        let leftovers: Vec<_> = fs::read_dir(root.path())?
            .map(|item| item.unwrap().file_name())
            .filter(|name| name.to_string_lossy().starts_with('.'))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }
    Ok(())
}

#[test]
fn resumes_after_stopping_at_any_point() -> io::Result<()> {
    for stop in [0, 1, 5, 40, 150] {
        let root = tempfile::tempdir()?;
        let (source, archive) = pack(root.path(), Container::V07(Protection::Normal))?;
        let destination = root.path().join("saida");
        let original = fs::metadata(&archive)?.len();
        STOP_AFTER.with(|cell| cell.set(stop));
        let first = unpack_consuming(&archive, &destination, &options());
        STOP_AFTER.with(|cell| cell.set(usize::MAX));
        let error = first.expect_err("the run stops early");
        assert_eq!(error.kind(), ErrorKind::Interrupted);
        assert!(journal_path(&archive).exists());
        assert!(fs::metadata(&archive)?.len() <= original);
        assert!(!destination.exists());
        // Another destination is refused while the first run is pending.
        assert!(unpack_consuming(&archive, &root.path().join("outra"), &options()).is_err());
        unpack_consuming(&archive, &destination, &options())?;
        assert_eq!(tree(&destination)?, tree(&source)?, "stop {stop}");
        assert!(!archive.exists() && !journal_path(&archive).exists());
    }
    Ok(())
}

#[test]
fn shrinks_the_archive_while_writing() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let (_, archive) = pack(root.path(), Container::V07(Protection::Normal))?;
    let original = fs::metadata(&archive)?.len();
    STOP_AFTER.with(|cell| cell.set(200));
    let _ = unpack_consuming(&archive, &root.path().join("saida"), &options());
    STOP_AFTER.with(|cell| cell.set(usize::MAX));
    // The parity, the metadata and the last chunks are gone.
    assert!(fs::metadata(&archive)?.len() < original * 3 / 4);
    Ok(())
}

#[test]
fn a_damaged_archive_is_refused_untouched() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let (_, archive) = pack(root.path(), Container::V07(Protection::Normal))?;
    let mut bytes = fs::read(&archive)?;
    bytes[5_000] ^= 0xff;
    fs::write(&archive, &bytes)?;
    let destination = root.path().join("saida");
    let error = unpack_consuming(&archive, &destination, &options()).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert_eq!(fs::read(&archive)?, bytes);
    assert!(!journal_path(&archive).exists() && !destination.exists());
    let names: Vec<_> = fs::read_dir(root.path())?
        .map(|item| item.unwrap().file_name())
        .collect();
    assert!(
        names
            .iter()
            .all(|name| !name.to_string_lossy().contains("holo-partial"))
    );
    Ok(())
}

#[test]
fn a_changed_journal_or_archive_stops_the_run() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let (_, archive) = pack(root.path(), Container::V07(Protection::Normal))?;
    let destination = root.path().join("saida");
    STOP_AFTER.with(|cell| cell.set(10));
    let _ = unpack_consuming(&archive, &destination, &options());
    STOP_AFTER.with(|cell| cell.set(usize::MAX));
    let journal = journal_path(&archive);
    let saved = fs::read(&journal)?;
    let mut damaged = saved.clone();
    damaged[20] ^= 1;
    fs::write(&journal, &damaged)?;
    assert!(unpack_consuming(&archive, &destination, &options()).is_err());
    fs::write(&journal, &saved)?;
    // A chunk that changed on disk is caught by its digest, and nothing more is cut.
    let mut bytes = fs::read(&archive)?;
    bytes[100] ^= 0xff;
    fs::write(&archive, &bytes)?;
    assert!(unpack_consuming(&archive, &destination, &options()).is_err());
    // The part that holds the changed chunk is still there.
    assert!(fs::metadata(&archive)?.len() > 100);
    Ok(())
}

#[test]
fn the_journal_round_trips() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let (_, archive_path) = pack(root.path(), Container::V08(Protection::Normal))?;
    let mut file = File::open(&archive_path)?;
    let length = file.metadata()?.len();
    let header = read_header(&mut file)?;
    let archive = open_checked(&archive_path, None)?;
    let plan = Plan::build(
        &archive,
        Path::new("a"),
        Path::new("b"),
        true,
        header,
        length,
    )?;
    let again = Plan::decode(&plan.encode()?)?;
    assert_eq!(again.order, plan.order);
    assert_eq!(again.reach, plan.reach);
    assert_eq!(again.files, plan.files);
    Ok(())
}

/// A cut must give the space back while the archive stays open, or the run would need room for
/// both copies after all.
#[test]
fn a_cut_frees_space_with_the_file_open() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let Some(_) = free_bytes(root.path()) else {
        return Ok(());
    };
    let path = root.path().join("grande.bin");
    let block = vec![7u8; 1 << 20];
    let mut file = File::create(&path)?;
    for _ in 0..128 {
        file.write_all(&block)?;
    }
    file.sync_all()?;
    drop(file);
    let mut file = OpenOptions::new().read(true).write(true).open(&path)?;
    let mut buffer = vec![0u8; 1 << 20];
    file.seek(SeekFrom::Start(100 << 20))?;
    file.read_exact(&mut buffer)?;
    let before = free_bytes(root.path()).unwrap();
    space::shrink(&file, 16 << 20)?;
    let freed = free_bytes(root.path()).unwrap().saturating_sub(before);
    // Other programs write to the volume too, so allow some noise.
    assert!(freed > 64 << 20, "freed only {freed} bytes");
    Ok(())
}
