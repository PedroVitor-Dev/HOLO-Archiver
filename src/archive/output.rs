//! Restored files are created, written and flushed on helper threads.
//!
//! With small entries, folder extraction spends most of its time in the file system: creating
//! each file, writing it and waiting until it reaches stable storage. The caller still verifies
//! every byte on its own thread and only hands finished files to the workers, so those waits
//! overlap with each other and with decoding. Bytes waiting for a worker stay under a fixed
//! budget, and `with_outputs` returns only after every queued file has been flushed.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use crate::profile::{self, Phase};
use crate::progress;

/// Files up to this size are restored in memory and written by a worker.
pub(super) const IN_MEMORY: u64 = 1 << 20;
/// Restored bytes waiting for a worker, at most, unless a single file is larger.
const QUEUED: usize = 16 << 20;
/// On NVMe with real-time antivirus, extraction stopped improving beyond four workers:
/// file creation started contending in the file system.
const WORKERS: usize = 4;

enum Job {
    /// Create a file with these verified bytes, then flush it.
    Write(PathBuf, Vec<u8>),
    /// Flush a file the caller has already written, then close it.
    Sync(File),
}

struct Shared {
    jobs: Mutex<Receiver<Job>>,
    queued: Mutex<usize>,
    drained: Condvar,
    failure: Mutex<Option<io::Error>>,
    /// Set when the restore fails: its staging directory will be discarded.
    abandoned: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) struct Outputs<'a> {
    sender: Sender<Job>,
    shared: &'a Shared,
}

impl Outputs<'_> {
    /// Queue a verified file for creation, writing and flushing.
    pub fn write(&self, path: PathBuf, bytes: Vec<u8>) -> io::Result<()> {
        self.check()?;
        {
            let _wait = profile::scope(Phase::OutputWait);
            let mut queued = lock(&self.shared.queued);
            while *queued > 0 && *queued + bytes.len() > QUEUED {
                queued = self
                    .shared
                    .drained
                    .wait(queued)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            *queued += bytes.len();
        }
        self.send(Job::Write(path, bytes))
    }

    /// Queue a written file for flushing and closing.
    pub fn sync(&self, file: File) -> io::Result<()> {
        self.check()?;
        self.send(Job::Sync(file))
    }

    fn send(&self, job: Job) -> io::Result<()> {
        self.sender
            .send(job)
            .map_err(|_| io::Error::other("output workers stopped"))
    }

    /// Stop early once a worker has failed.
    fn check(&self) -> io::Result<()> {
        match &*lock(&self.shared.failure) {
            Some(error) => Err(io::Error::new(error.kind(), error.to_string())),
            None => Ok(()),
        }
    }
}

/// Run `restore` with output workers and return once every queued file is on stable storage.
pub(super) fn with_outputs<T>(
    restore: impl FnOnce(&Outputs<'_>) -> io::Result<T>,
) -> io::Result<T> {
    let (sender, receiver) = mpsc::channel();
    let shared = Shared {
        jobs: Mutex::new(receiver),
        queued: Mutex::new(0),
        drained: Condvar::new(),
        failure: Mutex::new(None),
        abandoned: AtomicBool::new(false),
    };
    let result = thread::scope(|scope| {
        let handles: Vec<_> = (0..WORKERS)
            .map(|_| scope.spawn(|| work(&shared)))
            .collect();
        let outputs = Outputs {
            sender,
            shared: &shared,
        };
        let result = restore(&outputs);
        shared.abandoned.store(result.is_err(), Relaxed);
        drop(outputs);
        let _wait = profile::scope(Phase::OutputWait);
        for handle in handles {
            if let Err(panic) = handle.join() {
                std::panic::resume_unwind(panic);
            }
        }
        result
    })?;
    match shared
        .failure
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
    {
        Some(error) => Err(error),
        None => Ok(result),
    }
}

fn work(shared: &Shared) {
    loop {
        let job = lock(&shared.jobs).recv();
        let Ok(job) = job else { return };
        let skip = shared.abandoned.load(Relaxed) || lock(&shared.failure).is_some();
        let (result, size) = match job {
            Job::Write(path, bytes) => {
                let result = if skip {
                    Ok(())
                } else {
                    write_new(&path, &bytes).inspect(|()| {
                        progress::advance(bytes.len() as u64);
                        progress::file_done();
                    })
                };
                (result, bytes.len())
            }
            // The caller already counted the bytes while streaming them to the file.
            Job::Sync(file) => {
                let result = if skip {
                    Ok(())
                } else {
                    profile::time(Phase::Sync, || file.sync_all())
                        .inspect(|()| progress::file_done())
                };
                (result, 0)
            }
        };
        if size > 0 {
            *lock(&shared.queued) -= size;
            shared.drained.notify_all();
        }
        if let Err(error) = result {
            lock(&shared.failure).get_or_insert(error);
        }
    }
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = profile::time(Phase::OutputCreate, || File::create_new(path))?;
    profile::time(Phase::OutputWrite, || file.write_all(bytes))?;
    profile::time(Phase::Sync, || file.sync_all())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Cursor, ErrorKind};

    use super::*;
    use crate::archive::{Archive, pack_path};
    use crate::protected_len;

    fn noise(seed: u64, len: usize) -> Vec<u8> {
        let mut state = (seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 32) as u8
            })
            .collect()
    }

    #[test]
    fn queues_beyond_the_budget_and_flushes_every_file() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let files: Vec<_> = (0..40)
            .map(|index| {
                (
                    temp.path().join(format!("{index}.bin")),
                    noise(index, 1 << 20),
                )
            })
            .collect();
        with_outputs(|outputs| {
            for (path, bytes) in &files {
                outputs.write(path.clone(), bytes.clone())?;
            }
            Ok(())
        })?;
        for (path, bytes) in &files {
            assert_eq!(&fs::read(path)?, bytes);
        }
        Ok(())
    }

    #[test]
    fn returns_the_first_worker_failure_or_the_restore_error() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let failed = with_outputs(|outputs| {
            outputs.write(temp.path().join("missing/first.bin"), vec![1; 10])?;
            for index in 0..50 {
                outputs.write(temp.path().join(format!("{index}.bin")), vec![2; 10])?;
            }
            Ok(())
        });
        assert_eq!(failed.unwrap_err().kind(), ErrorKind::NotFound);

        let stopped = with_outputs(|outputs| {
            outputs.write(temp.path().join("queued.bin"), vec![3; 10])?;
            Err::<(), _>(io::Error::new(ErrorKind::InvalidData, "digest mismatch"))
        });
        assert_eq!(stopped.unwrap_err().kind(), ErrorKind::InvalidData);
        Ok(())
    }

    #[test]
    fn folder_extraction_restores_small_streamed_and_empty_entries() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let input = temp.path().join("input");
        let mut expected = Vec::new();
        fs::create_dir_all(input.join("empty-dir"))?;
        expected.push(("empty.txt".to_owned(), Vec::new()));
        expected.push((
            "large.bin".to_owned(),
            noise(7, IN_MEMORY as usize + 12_345),
        ));
        for directory in 0..12 {
            for file in 0..25 {
                let text = format!("note {directory}/{file}\n").repeat(1 + file * 7);
                expected.push((
                    format!("nested/dir-{directory:02}/note-{file:02}.txt"),
                    text.into(),
                ));
            }
        }
        for (name, bytes) in &expected {
            let path = input.join(name);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, bytes)?;
        }
        let archive = temp.path().join("archive.holo");
        pack_path(&input, &archive)?;
        let restored = temp.path().join("restored");
        Archive::open(File::open(&archive)?)?.extract_directory(&restored)?;
        assert!(restored.join("empty-dir").is_dir());
        assert_eq!(fs::read_dir(restored.join("empty-dir"))?.count(), 0);
        for (name, bytes) in &expected {
            assert_eq!(&fs::read(restored.join(name))?, bytes, "{name}");
        }
        Ok(())
    }

    #[test]
    fn folder_extraction_publishes_nothing_when_a_group_is_lost() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let input = temp.path().join("input");
        fs::create_dir(&input)?;
        for index in 0..3 {
            fs::write(
                input.join(format!("{index}.bin")),
                noise(index + 11, 200_000),
            )?;
        }
        let archive = temp.path().join("archive.holo");
        pack_path(&input, &archive)?;
        let mut bytes = fs::read(&archive)?;
        let layout = Archive::open(Cursor::new(&bytes))?.shared.unwrap();
        assert!(layout.groups.len() >= 3);
        let start = layout.groups[1].position as usize;
        bytes[start..start + protected_len(layout.groups[1].length)].fill(0);

        let restored = temp.path().join("restored");
        let error = Archive::open(Cursor::new(bytes))?
            .extract_directory(&restored)
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
        assert!(!restored.exists());
        for entry in fs::read_dir(temp.path())? {
            let name = entry?.file_name();
            assert!(!name.to_string_lossy().starts_with(".holo-"), "{name:?}");
        }
        Ok(())
    }
}
