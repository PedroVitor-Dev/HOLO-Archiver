//! Opt-in progress counters for long operations.
//!
//! The CLI enables them when `HOLO_PROGRESS` is set and reports them while a command runs.
//! The counters only grow: `plan` adds to the expected totals, and `advance`, `reach` and
//! `file_done` record what is finished. While disabled, each call costs one relaxed atomic load.

use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

static ENABLED: AtomicBool = AtomicBool::new(false);
static TOTAL_BYTES: AtomicU64 = AtomicU64::new(0);
static DONE_BYTES: AtomicU64 = AtomicU64::new(0);
static TOTAL_FILES: AtomicU64 = AtomicU64::new(0);
static DONE_FILES: AtomicU64 = AtomicU64::new(0);

/// Work finished so far and work expected, in bytes and files. A total of zero is unknown.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Progress {
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub done_files: u64,
    pub total_files: u64,
}

/// Start counting for the rest of the process.
pub fn enable() {
    ENABLED.store(true, Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Relaxed)
}

pub fn snapshot() -> Progress {
    Progress {
        done_bytes: DONE_BYTES.load(Relaxed),
        total_bytes: TOTAL_BYTES.load(Relaxed),
        done_files: DONE_FILES.load(Relaxed),
        total_files: TOTAL_FILES.load(Relaxed),
    }
}

/// Expect `bytes` more bytes in `files` more files.
pub fn plan(bytes: u64, files: u64) {
    if enabled() {
        TOTAL_BYTES.fetch_add(bytes, Relaxed);
        TOTAL_FILES.fetch_add(files, Relaxed);
    }
}

/// Record `bytes` more finished bytes.
pub fn advance(bytes: u64) {
    if enabled() {
        DONE_BYTES.fetch_add(bytes, Relaxed);
    }
}

/// Record that at least `bytes` bytes are finished, for work measured by a position.
pub fn reach(bytes: u64) {
    if enabled() {
        DONE_BYTES.fetch_max(bytes, Relaxed);
    }
}

/// Record one more finished file.
pub fn file_done() {
    if enabled() {
        DONE_FILES.fetch_add(1, Relaxed);
    }
}

/// A writer whose written bytes count as finished.
pub struct Counted<W>(pub W);

impl<W: Write> Write for Counted<W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let count = self.0.write(buffer)?;
        advance(count as u64);
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
