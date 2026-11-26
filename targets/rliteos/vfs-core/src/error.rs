//! The VFS errno ABI (`REQ_vfs_errno_001`): every fallible VFS operation
//! returns a [`VfsError`] with a standard errno code.

/// VFS errors, mapped to the standard errno ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VfsError {
    /// ENOENT — no such file or directory.
    NotFound,
    /// EBADF — bad file descriptor.
    BadFd,
    /// EINVAL — invalid argument.
    Invalid,
    /// ENOSPC — no space left on device.
    NoSpace,
    /// ENFILE — file descriptor table exhausted.
    FdTableFull,
    /// ENOTDIR — a path component is not a directory.
    NotDir,
    /// EISDIR — the path is a directory.
    IsDir,
    /// EACCES — permission denied.
    Access,
    /// EEXIST — the entry already exists.
    Exists,
}

impl VfsError {
    /// The standard errno number of this error (`REQ_vfs_errno_001`).
    pub const fn errno(self) -> u32 {
        match self {
            VfsError::NotFound => 2,
            VfsError::BadFd => 9,
            VfsError::Invalid => 22,
            VfsError::NoSpace => 28,
            VfsError::FdTableFull => 24, // EMFILE
            VfsError::NotDir => 20,
            VfsError::IsDir => 21,
            VfsError::Access => 13,
            VfsError::Exists => 17,
        }
    }
}

/// Result alias for the VFS contract.
pub type VfsResult<T> = Result<T, VfsError>;
