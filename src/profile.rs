//! Opt-in phase timers for performance diagnostics.
//!
//! The CLI enables them when `HOLO_PROFILE` is set. Each timed region is a leaf: no phase
//! contains another. On the main thread, the phases therefore add up to at most the wall time
//! of the command. Output threads run `output-create`, `output-write` and `sync` in parallel
//! during folder extraction, so those can add up to more; `output-wait` is the time the main
//! thread spent waiting for them. While disabled, a timer costs one relaxed atomic load.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

#[derive(Clone, Copy)]
pub(crate) enum Phase {
    /// Listing directories and checking source metadata.
    Scan,
    /// Reading source files.
    SourceRead,
    /// Finding FastCDC boundaries, excluding source reads.
    Chunking,
    /// Chunk, payload and file digests on the write path, plus deduplication lookups.
    ChunkHash,
    /// Codec routing and compression.
    Encode,
    /// RaptorQ encoding, capsule assembly and protection group digests.
    Protect,
    /// Writing archive bytes.
    ArchiveWrite,
    /// Validating and serializing the manifest.
    Manifest,
    /// Opening an archive: footer, manifest recovery, parsing and validation.
    Open,
    /// Reading archive bytes on the healthy path.
    ArchiveRead,
    /// Capsule checksums and stored payload digests.
    CapsuleCheck,
    /// Reconstructing a protection group from the available symbols.
    Recover,
    /// Block decompression.
    Decode,
    /// Restored chunk and file digests.
    ContentCheck,
    /// Creating staging directories and output files.
    OutputCreate,
    /// Writing restored bytes.
    OutputWrite,
    /// Flushing files to stable storage.
    Sync,
    /// Waiting for output threads: a full queue or the final flushes.
    OutputWait,
    /// Atomic renames that publish the result.
    Publish,
}

const NAMES: [&str; 19] = [
    "scan",
    "source-read",
    "chunking",
    "chunk-hash",
    "encode",
    "protect",
    "archive-write",
    "manifest",
    "open",
    "archive-read",
    "capsule-check",
    "recover",
    "decode",
    "content-check",
    "output-create",
    "output-write",
    "sync",
    "output-wait",
    "publish",
];

static ENABLED: AtomicBool = AtomicBool::new(false);
static NANOS: [AtomicU64; NAMES.len()] = [const { AtomicU64::new(0) }; NAMES.len()];
static CALLS: [AtomicU64; NAMES.len()] = [const { AtomicU64::new(0) }; NAMES.len()];

/// Accumulated time of one phase since the process started.
pub struct PhaseTotal {
    pub phase: &'static str,
    pub calls: u64,
    pub nanos: u64,
}

/// Start collecting phase timers for the rest of the process.
pub fn enable() {
    ENABLED.store(true, Relaxed);
}

/// Phases that ran at least once, in pipeline order.
pub fn totals() -> Vec<PhaseTotal> {
    NAMES
        .iter()
        .zip(NANOS.iter().zip(&CALLS))
        .map(|(&phase, (nanos, calls))| PhaseTotal {
            phase,
            calls: calls.load(Relaxed),
            nanos: nanos.load(Relaxed),
        })
        .filter(|total| total.calls > 0)
        .collect()
}

pub(crate) struct Scope {
    phase: Phase,
    started: Option<Instant>,
    excluded: Option<(Phase, u64)>,
}

impl Drop for Scope {
    fn drop(&mut self) {
        if let Some(started) = self.started {
            let mut nanos = started.elapsed().as_nanos() as u64;
            if let Some((phase, before)) = self.excluded {
                nanos = nanos.saturating_sub(NANOS[phase as usize].load(Relaxed) - before);
            }
            NANOS[self.phase as usize].fetch_add(nanos, Relaxed);
            CALLS[self.phase as usize].fetch_add(1, Relaxed);
        }
    }
}

/// Time the rest of the enclosing block as `phase`.
pub(crate) fn scope(phase: Phase) -> Scope {
    Scope {
        phase,
        started: ENABLED.load(Relaxed).then(Instant::now),
        excluded: None,
    }
}

/// Like `scope`, minus the time that `nested` accumulates meanwhile.
pub(crate) fn scope_excluding(phase: Phase, nested: Phase) -> Scope {
    let mut scope = scope(phase);
    if scope.started.is_some() {
        scope.excluded = Some((nested, NANOS[nested as usize].load(Relaxed)));
    }
    scope
}

pub(crate) fn time<T>(phase: Phase, run: impl FnOnce() -> T) -> T {
    let _scope = scope(phase);
    run()
}

/// A reader whose reads count as `phase`.
pub(crate) struct TimedRead<R>(pub R, pub Phase);

impl<R: std::io::Read> std::io::Read for TimedRead<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        time(self.1, || self.0.read(buffer))
    }
}
