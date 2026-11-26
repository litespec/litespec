//! The bounded file-descriptor table (`REQ_vfs_fd_001`, `REQ_vfs_open_001`,
//! `REQ_vfs_close_001`): allocation is unique, the table is bounded, and the
//! per-descriptor offset implements `offset' = offset + bytes_read`.

use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::error::{VfsError, VfsResult};
use crate::fs::FileSystem;

/// One open descriptor.
pub struct FdEntry {
    /// The owning file-system implementation.
    pub fs: Rc<RefCell<dyn FileSystem>>,
    /// The implementation-level file id.
    pub file: u64,
    /// The current file offset (`offset` in REQ_vfs_read_001).
    pub offset: u64,
}

/// The fd table: the LIR's `fds` set, as a bounded slot vector.
pub struct FdTable {
    entries: Vec<Option<FdEntry>>,
}

impl FdTable {
    /// Create a table with `max_fds` slots.
    pub fn new(max_fds: usize) -> Self {
        Self { entries: (0..max_fds).map(|_| None).collect() }
    }

    /// Allocate the lowest free descriptor and register `entry`
    /// (`REQ_vfs_open_001`: `fds' = (fds \\ {fd}) ∪ {fd}` — idempotent add).
    pub fn allocate(&mut self, entry: FdEntry) -> VfsResult<u32> {
        for (i, slot) in self.entries.iter_mut().enumerate() {
            if slot.is_none() {
                *slot = Some(entry);
                return Ok(i as u32);
            }
        }
        Err(VfsError::FdTableFull)
    }

    /// Look up an entry.
    pub fn get(&self, fd: u32) -> VfsResult<&FdEntry> {
        self.entries
            .get(fd as usize)
            .and_then(|e| e.as_ref())
            .ok_or(VfsError::BadFd)
    }

    /// Mutably look up an entry.
    pub fn get_mut(&mut self, fd: u32) -> VfsResult<&mut FdEntry> {
        self.entries
            .get_mut(fd as usize)
            .and_then(|e| e.as_mut())
            .ok_or(VfsError::BadFd)
    }

    /// Free a descriptor (`REQ_vfs_close_001`: remove from `fds`).
    pub fn free(&mut self, fd: u32) -> VfsResult<()> {
        let slot = self.entries.get_mut(fd as usize).ok_or(VfsError::BadFd)?;
        if slot.is_none() {
            return Err(VfsError::BadFd);
        }
        *slot = None;
        Ok(())
    }

    /// True when the descriptor is open.
    pub fn is_open(&self, fd: u32) -> bool {
        self.entries.get(fd as usize).map(|e| e.is_some()).unwrap_or(false)
    }

    /// The descriptor's current offset.
    pub fn offset(&self, fd: u32) -> Option<u64> {
        self.entries.get(fd as usize).and_then(|e| e.as_ref().map(|e| e.offset))
    }
}
