//! The VFS orchestration layer: mount table + fd table + path resolution.
//! System-call-level dispatch (open/read/write/close/seek/mount/unmount) lives
//! here and stays unchanged regardless of the implementation
//! (`REQ_vfs_fs_trait_001`).

use alloc::rc::Rc;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::error::{VfsError, VfsResult};
use crate::fd_table::{FdEntry, FdTable};
use crate::fs::{FileSystem, Stat};
use crate::path::normalize;

struct Mount {
    prefix: &'static str,
    fs: Rc<RefCell<dyn FileSystem>>,
}

/// The VFS instance: the fd table (`fds`) and the mount table.
pub struct Vfs {
    /// The fd table — the LIR's `fds` set.
    pub fds: FdTable,
    mounts: Vec<Mount>,
}

impl Vfs {
    /// Create a VFS with a bounded fd table.
    pub fn new(max_fds: usize) -> Self {
        Self { fds: FdTable::new(max_fds), mounts: Vec::new() }
    }

    /// Bind an implementation at a mount point (`REQ_vfs_mount_001`).
    pub fn mount(&mut self, prefix: &'static str, fs: Rc<RefCell<dyn FileSystem>>) -> VfsResult<()> {
        if self.mounts.iter().any(|m| m.prefix == prefix) {
            return Err(VfsError::Exists);
        }
        self.mounts.push(Mount { prefix, fs });
        Ok(())
    }

    /// Unbind a mount point.
    pub fn unmount(&mut self, prefix: &str) -> VfsResult<()> {
        let before = self.mounts.len();
        self.mounts.retain(|m| m.prefix != prefix);
        if self.mounts.len() == before {
            return Err(VfsError::NotFound);
        }
        Ok(())
    }

    fn resolve(&mut self, path: &str) -> VfsResult<(Rc<RefCell<dyn FileSystem>>, alloc::string::String)> {
        let norm = normalize(path);
        let mut best: Option<(Rc<RefCell<dyn FileSystem>>, alloc::string::String, usize)> = None;
        for m in &self.mounts {
            if norm == m.prefix || norm.starts_with(m.prefix) {
                let tail = norm[m.prefix.len()..].to_string();
                if best.is_none() || m.prefix.len() > best.as_ref().unwrap().2 {
                    best = Some((m.fs.clone(), tail, m.prefix.len()));
                }
            }
        }
        match best {
            Some((fs, tail, _)) => Ok((fs, tail)),
            None => Err(VfsError::NotFound),
        }
    }

    /// Open a path: allocate + register an fd (`REQ_vfs_open_001`).
    pub fn open(&mut self, path: &str) -> VfsResult<u32> {
        let (fs, tail) = self.resolve(path)?;
        let file = fs.borrow_mut().open(&tail)?;
        let entry = FdEntry { fs, file, offset: 0 };
        self.fds.allocate(entry)
    }

    /// Read at the descriptor's offset, advancing it by the bytes returned
    /// (`REQ_vfs_read_001`: `offset' = offset + bytes_read`).
    pub fn read(&mut self, fd: u32, buf: &mut [u8]) -> VfsResult<usize> {
        let offset = self.fds.get(fd)?.offset;
        let (fs, file) = {
            let entry = self.fds.get(fd)?;
            (entry.fs.clone(), entry.file)
        };
        let n = fs.borrow_mut().read(file, offset, buf)?;
        self.fds.get_mut(fd)?.offset += n as u64;
        Ok(n)
    }

    /// Write at the descriptor's offset, advancing it by the bytes written.
    pub fn write(&mut self, fd: u32, buf: &[u8]) -> VfsResult<usize> {
        let offset = self.fds.get(fd)?.offset;
        let (fs, file) = {
            let entry = self.fds.get(fd)?;
            (entry.fs.clone(), entry.file)
        };
        let n = fs.borrow_mut().write(file, offset, buf)?;
        self.fds.get_mut(fd)?.offset += n as u64;
        Ok(n)
    }

    /// Set the descriptor's offset (`REQ_vfs_seek_001`: `offset' = pos`).
    pub fn seek(&mut self, fd: u32, pos: u64) -> VfsResult<()> {
        self.fds.get_mut(fd)?.offset = pos;
        Ok(())
    }

    /// Close a descriptor (`REQ_vfs_close_001`): remove it from the table and
    /// close at the implementation level.
    pub fn close(&mut self, fd: u32) -> VfsResult<()> {
        let (fs, file) = {
            let entry = self.fds.get(fd)?;
            (entry.fs.clone(), entry.file)
        };
        fs.borrow_mut().close(file)?;
        self.fds.free(fd)
    }

    /// Stat a path through the mount table.
    pub fn stat(&mut self, path: &str) -> VfsResult<Stat> {
        let (fs, tail) = self.resolve(path)?;
        let st = fs.borrow_mut().stat(&tail);
        st
    }

    /// Create a directory through the mount table.
    pub fn mkdir(&mut self, path: &str) -> VfsResult<()> {
        let (fs, tail) = self.resolve(path)?;
        let r = fs.borrow_mut().mkdir(&tail);
        r
    }

    /// Remove a path through the mount table.
    pub fn unlink(&mut self, path: &str) -> VfsResult<()> {
        let (fs, tail) = self.resolve(path)?;
        let r = fs.borrow_mut().unlink(&tail);
        r
    }
}
