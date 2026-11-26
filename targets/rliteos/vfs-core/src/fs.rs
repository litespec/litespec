//! The `FileSystem` trait contract (`REQ_vfs_fs_trait_001`): what every
//! implementation (RHFS first) must provide. The trait surface is
//! implementation-agnostic; the VFS layer owns fd management, offsets, mounts
//! and path resolution.

use crate::error::VfsResult;

/// File kinds for stat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// A regular file.
    File,
    /// A directory.
    Dir,
}

/// Stat result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stat {
    /// Size in bytes.
    pub size: u64,
    /// The entry kind.
    pub kind: FileKind,
}

/// The file-system implementation contract.
pub trait FileSystem {
    /// Open the file at `path`; returns an opaque file id.
    fn open(&mut self, path: &str) -> VfsResult<u64>;

    /// Read up to `buf.len()` bytes starting at `pos`; returns the count read.
    fn read(&mut self, file: u64, pos: u64, buf: &mut [u8]) -> VfsResult<usize>;

    /// Write `buf` at `pos`; returns the count written.
    fn write(&mut self, file: u64, pos: u64, buf: &[u8]) -> VfsResult<usize>;

    /// Close the file id at the implementation level.
    fn close(&mut self, file: u64) -> VfsResult<()>;

    /// Create a directory.
    fn mkdir(&mut self, path: &str) -> VfsResult<()>;

    /// Stat a path.
    fn stat(&mut self, path: &str) -> VfsResult<Stat>;

    /// Remove a file or empty directory.
    fn unlink(&mut self, path: &str) -> VfsResult<()>;
}
