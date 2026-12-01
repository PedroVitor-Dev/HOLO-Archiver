//! Mount an archive as a read-only drive.
//!
//! On Windows this uses WinFsp, which the user installs once. Other systems report that mounting
//! is not available yet.

use std::io;
use std::path::Path;

mod tree;
#[cfg(windows)]
mod winfsp;

pub use tree::{Kind, Node, ROOT, Tree};

/// Mount `archive` at `mountpoint`, or at a free drive letter, until stdin closes or Ctrl+C.
pub fn mount(
    archive: &Path,
    mountpoint: Option<&str>,
    dictionaries: Option<&Path>,
) -> io::Result<()> {
    #[cfg(windows)]
    {
        winfsp::mount(archive, mountpoint, dictionaries)
    }
    #[cfg(not(windows))]
    {
        let _ = (archive, mountpoint, dictionaries);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "mounting archives is available on Windows only for now",
        ))
    }
}

/// Whether this system can mount archives right now.
pub fn available() -> bool {
    #[cfg(windows)]
    {
        winfsp::available()
    }
    #[cfg(not(windows))]
    {
        false
    }
}
