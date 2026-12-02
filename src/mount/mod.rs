//! Mount an archive as a read-only filesystem without materializing its entries.

use std::io;
use std::path::Path;

#[cfg(any(target_os = "linux", all(target_os = "macos", feature = "macfuse")))]
mod fuse;
mod tree;
#[cfg(windows)]
mod winfsp;

pub use tree::{Kind, Node, ROOT, Tree};

/// Mount on a Windows drive letter or on an existing empty Unix directory.
pub fn mount(
    archive: &Path,
    mountpoint: Option<&str>,
    dictionaries: Option<&Path>,
) -> io::Result<()> {
    #[cfg(windows)]
    {
        winfsp::mount(archive, mountpoint, dictionaries)
    }
    #[cfg(any(target_os = "linux", all(target_os = "macos", feature = "macfuse")))]
    {
        let path = mountpoint.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "pass an existing empty directory as the mountpoint",
            )
        })?;
        fuse::mount(archive, path, dictionaries)
    }
    #[cfg(not(any(
        windows,
        target_os = "linux",
        all(target_os = "macos", feature = "macfuse")
    )))]
    {
        let _ = (archive, mountpoint, dictionaries);
        let message = if cfg!(target_os = "macos") {
            "mounting requires a build with --features macfuse and an installed macFUSE runtime"
        } else {
            "mounting archives is unsupported on this platform"
        };
        Err(io::Error::new(io::ErrorKind::Unsupported, message))
    }
}

/// Whether a native mount backend is present.
pub fn available() -> bool {
    #[cfg(windows)]
    {
        winfsp::available()
    }
    #[cfg(target_os = "linux")]
    {
        Path::new("/dev/fuse").exists()
    }
    #[cfg(all(target_os = "macos", feature = "macfuse"))]
    {
        true
    }
    #[cfg(not(any(
        windows,
        target_os = "linux",
        all(target_os = "macos", feature = "macfuse")
    )))]
    {
        false
    }
}
