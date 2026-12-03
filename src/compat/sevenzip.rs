use std::ffi::CStr;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use super::{Action, Entries, Header, invalid, publish, stage};

pub(super) fn executable(tool: Option<&Path>) -> io::Result<PathBuf> {
    if let Some(path) = tool
        .map(Path::to_path_buf)
        .or_else(|| std::env::var_os("HOLO_7Z").map(PathBuf::from))
    {
        let path = std::path::absolute(path)?;
        if path.is_file() {
            return Ok(path);
        }
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("7-Zip executable not found: {}", path.display()),
        ));
    }
    #[cfg(windows)]
    for key in ["ProgramW6432", "ProgramFiles"] {
        if let Some(directory) = std::env::var_os(key) {
            let path = PathBuf::from(directory).join("7-Zip").join("7z.exe");
            if path.is_absolute() && path.is_file() {
                return Ok(path);
            }
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for directory in std::env::split_paths(&paths).filter(|path| path.is_absolute()) {
            let names: &[&str] = if cfg!(windows) {
                &["7z.exe", "7zz.exe"]
            } else {
                &["7zz", "7z"]
            };
            for name in names {
                let path = directory.join(name);
                if path.is_file() {
                    return Ok(path);
                }
            }
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "7-Zip executable unavailable; set HOLO_7Z or use --7z EXECUTABLE",
    ))
}

fn run(mut command: Command, password: Option<&CStr>) -> io::Result<Output> {
    if password.is_none() {
        return checked(command.output()?);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    send_password(&mut child, password)?;
    checked(child.wait_with_output()?)
}

fn send_password(child: &mut Child, password: Option<&CStr>) -> io::Result<()> {
    if let Some(mut input) = child.stdin.take()
        && let Some(password) = password
    {
        let result = input
            .write_all(password.to_bytes())
            .and_then(|()| input.write_all(b"\n"));
        if let Err(error) = result
            && error.kind() != io::ErrorKind::BrokenPipe
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    }
    Ok(())
}

fn checked(output: Output) -> io::Result<Output> {
    if output.status.success() {
        return Ok(output);
    }
    let error = String::from_utf8_lossy(&output.stderr);
    let message = error
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("operation failed");
    Err(invalid(format!("7-Zip exit {}: {message}", output.status)))
}

pub(super) fn export(
    tool: Option<&Path>,
    format: &str,
    source: &Path,
    destination: &Path,
) -> io::Result<()> {
    let tool = executable(tool)?;
    let source = export_source(source, destination)?;
    let staging = stage(destination)?;
    let output = std::path::absolute(staging.path().join(format!("archive.{format}")))?;
    encode(&tool, format, &source, &output, None)?;
    test(&tool, &output, None)?;
    renamore::rename_exclusive(&output, destination)
}

pub(super) fn export_split(
    tool: Option<&Path>,
    format: &str,
    source: &Path,
    destination: &Path,
    name: &str,
    bytes: u64,
) -> io::Result<()> {
    let tool = executable(tool)?;
    let source = export_source(source, destination)?;
    let staging = stage(destination)?;
    let output = std::path::absolute(staging.path().join(name))?;
    encode(&tool, format, &source, &output, Some(bytes))?;
    test(&tool, &output.with_file_name(format!("{name}.001")), None)?;
    publish(staging, destination)
}

fn export_source(source: &Path, destination: &Path) -> io::Result<PathBuf> {
    let source = std::path::absolute(source)?;
    let source_path = source.canonicalize()?;
    let output_parent = super::parent(destination).canonicalize()?;
    if source_path.is_dir() && output_parent.starts_with(&source_path) {
        return Err(invalid("place the archive outside the source folder"));
    }
    Ok(source)
}

fn encode(
    tool: &Path,
    format: &str,
    source: &Path,
    output: &Path,
    bytes: Option<u64>,
) -> io::Result<()> {
    let name = source
        .file_name()
        .ok_or_else(|| invalid("select a file or folder below the drive root"))?;
    // A path prefix stops 7-Zip from interpreting a source starting with @ as a list file.
    let relative = Path::new(".").join(name);
    let mut command = Command::new(tool);
    command
        .current_dir(super::parent(source))
        .args(["a", "-bd", "-bso0", "-bsp0", "-sccUTF-8", "-spd"])
        .arg(format!("-t{format}"));
    if let Some(bytes) = bytes {
        command.arg(format!("-v{bytes}b"));
    }
    command.arg("--").arg(output).arg(relative);
    run(command, None)?;
    Ok(())
}

fn test(tool: &Path, input: &Path, password: Option<&CStr>) -> io::Result<()> {
    let mut command = Command::new(tool);
    command
        .args(["t", "-bd", "-bso0", "-bsp0", "-sccUTF-8", "--"])
        .arg(input);
    run(command, password)?;
    Ok(())
}

pub(super) fn read(
    tool: Option<&Path>,
    input: &Path,
    action: Action<'_>,
    password: Option<&CStr>,
) -> io::Result<()> {
    let tool = executable(tool)?;
    let input = std::path::absolute(input)?;
    let meta = fs::metadata(&input)?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(invalid("input must be a nonempty archive file"));
    }
    if matches!(action, Action::Test) {
        test(&tool, &input, password)?;
        println!("OK\t7-Zip");
        return Ok(());
    }
    let mut command = Command::new(&tool);
    command
        .args(["l", "-slt", "-ba", "-sccUTF-8", "--"])
        .arg(&input);
    let listing = run(command, password)?;
    let text =
        std::str::from_utf8(&listing.stdout).map_err(|_| invalid("7-Zip listing is not UTF-8"))?;
    let headers = parse_listing(text)?;
    let mut entries = Entries::default();
    let mut paths = Vec::new();
    for header in &headers {
        if let Some(path) = entries.record(header)? {
            paths.push((path, header));
        }
    }
    match action {
        Action::List => entries.print("7-Zip", meta.len()),
        Action::Extract(destination) => {
            for (_, header) in &paths {
                if !header.directory {
                    super::require_regular(header)?;
                }
            }
            let stage = stage(destination)?;
            for (path, header) in paths {
                let output = stage.path().join(path);
                if header.directory {
                    fs::create_dir_all(output)?;
                } else {
                    fs::create_dir_all(super::parent(&output))?;
                    extract_entry(&tool, &input, password, header, &output)?;
                }
            }
            publish(stage, destination)
        }
        Action::Entry(path, destination) => {
            let (_, header) = paths.iter().find(|(name, _)| name == path).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, format!("entry not found: {path}"))
            })?;
            super::require_regular(header)?;
            let stage = stage(destination)?;
            let output = stage.path().join("entry");
            extract_entry(&tool, &input, password, header, &output)?;
            renamore::rename_exclusive(&output, destination)
        }
        Action::Test => unreachable!(),
    }
}

fn extract_entry(
    tool: &Path,
    input: &Path,
    password: Option<&CStr>,
    header: &Header,
    target: &Path,
) -> io::Result<()> {
    let file = File::create_new(target)?;
    let mut command = Command::new(tool);
    command
        .args([
            "x",
            "-so",
            "-spd",
            "-bso0",
            "-bsp0",
            "-sccUTF-8",
            "-y",
            "--",
        ])
        .arg(input)
        .arg(&header.path)
        .stdin(if password.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    let mut child = command.spawn()?;
    send_password(&mut child, password)?;
    // The decoder never receives an output directory. HOLO alone creates the files.
    let data = super::write_data(&mut child.stdout.take().unwrap(), header, file);
    if data.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    data?;
    if !status.success() {
        return Err(invalid(format!(
            "7-Zip exit {status} while extracting {:?}",
            header.path
        )));
    }
    Ok(())
}

fn parse_listing(text: &str) -> io::Result<Vec<Header>> {
    let mut headers = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if line.is_empty() || line == "Enter password (will not be echoed):" {
            continue;
        }
        let path = line
            .strip_prefix("Path = ")
            .ok_or_else(|| invalid("invalid 7-Zip entry listing"))?;
        let mut directory = false;
        let mut link = false;
        let mut size = None;
        while lines.peek().is_some_and(|line| !line.is_empty()) {
            let (key, value) = lines
                .next()
                .unwrap()
                .split_once(" = ")
                .ok_or_else(|| invalid("multi-line 7-Zip metadata is unsupported"))?;
            match key {
                "Path" => return Err(invalid("duplicate path in 7-Zip entry listing")),
                "Folder" => directory |= value == "+",
                "Size" if size.is_none() => {
                    size = Some(
                        value
                            .parse::<u64>()
                            .map_err(|_| invalid("invalid 7-Zip entry size"))?,
                    )
                }
                "Size" => return Err(invalid("duplicate size in 7-Zip entry listing")),
                "Attributes" | "Mode" => {
                    for attr in value.split_whitespace() {
                        directory |= attr.starts_with('D') || attr.starts_with('d');
                        link |= attr.starts_with(['l', 'b', 'c', 'p', 's']);
                    }
                }
                "Hard Link" | "Symbolic Link" | "Alternate Stream" => {
                    link |= !value.is_empty() && value != "-"
                }
                _ => {}
            }
        }
        let size = size.ok_or_else(|| invalid("7-Zip entry size missing"))?;
        headers.push(Header {
            path: path.to_owned(),
            directory: directory && !link,
            regular: !directory && !link,
            size: Some(size),
            modified: None,
        });
    }
    Ok(headers)
}
