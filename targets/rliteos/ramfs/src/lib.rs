//! `ramfs` — the volatile in-memory file system (requirements/ramfs.yaml).
//!
//! Kernel-space implementation of the `FileSystem` trait from `vfs_core`
//! (REQ_ramfs_trait_001, REQ_ramfs_placement_001): an in-memory vnode tree
//! with a size cap (REQ_ramfs_write_001: `total_size <= max_size`, ENOSPC
//! otherwise), unlink reclamation (REQ_ramfs_unlink_001), and no persistence
//! contract (REQ_ramfs_volatile_001). Mounts at `/tmp` and `/dev` through the
//! VFS layer (REQ_ramfs_mount_001).
//!
//! The requirement LIR names are the implementation observables: the vnode
//! set is `entries`, per-node `size` derives from the data, and `total_size`
//! tracks the store-wide cap.

#![no_std]

extern crate alloc;
extern crate vfs_core;

use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

use vfs_core::{FileKind, FileSystem, Stat, VfsError, VfsResult};

struct Entry {
    data: Vec<u8>,
    kind: FileKind,
}

impl Entry {
    fn size(&self) -> usize {
        self.data.len()
    }
}

/// The in-memory file system: a bounded store of vnode entries.
pub struct RamFs {
    entries: Vec<Option<Entry>>,
    names: Vec<(String, u64)>,
    /// Sum of all entry sizes (`total_size` in REQ_ramfs_write_001).
    pub total_size: usize,
    /// The store cap (`max_size` in REQ_ramfs_write_001).
    pub max_size: usize,
}

impl RamFs {
    /// Create an empty ramfs with the given store cap in bytes.
    pub fn new(max_size: usize) -> Self {
        Self { entries: Vec::new(), names: Vec::new(), total_size: 0, max_size }
    }

    /// Create (or overwrite) a regular file with the given contents —
    /// respecting the store cap (ENOSPC when exceeded).
    pub fn create_file(&mut self, path: &str, data: &[u8]) -> VfsResult<()> {
        if let Ok(id) = self.lookup(path) {
            let entry = self.entries[id as usize].as_mut().unwrap();
            self.total_size -= entry.size();
            if self.total_size + data.len() > self.max_size {
                self.total_size += entry.size();
                return Err(VfsError::NoSpace);
            }
            entry.data.clear();
            entry.data.extend_from_slice(data);
            self.total_size += data.len();
            return Ok(());
        }
        if self.total_size + data.len() > self.max_size {
            return Err(VfsError::NoSpace);
        }
        self.insert(path, Entry { data: data.to_vec(), kind: FileKind::File })?;
        self.total_size += data.len();
        Ok(())
    }

    fn lookup(&self, path: &str) -> VfsResult<u64> {
        let id = self
            .names
            .iter()
            .find(|(n, _)| n == path)
            .map(|(_, id)| *id)
            .ok_or(VfsError::NotFound)?;
        if self.entries[id as usize].is_none() {
            return Err(VfsError::NotFound);
        }
        Ok(id)
    }

    fn insert(&mut self, path: &str, entry: Entry) -> VfsResult<u64> {
        if self.lookup(path).is_ok() {
            return Err(VfsError::Exists);
        }
        let id = self.entries.len() as u64;
        self.entries.push(Some(entry));
        self.names.push((path.to_string(), id));
        Ok(id)
    }
}

impl FileSystem for RamFs {
    fn open(&mut self, path: &str) -> VfsResult<u64> {
        self.lookup(path)
    }

    fn read(&mut self, file: u64, pos: u64, buf: &mut [u8]) -> VfsResult<usize> {
        let entry = self.entries[file as usize].as_ref().ok_or(VfsError::BadFd)?;
        let start = pos.min(entry.size() as u64) as usize;
        let n = buf.len().min(entry.size() - start);
        buf[..n].copy_from_slice(&entry.data[start..start + n]);
        Ok(n)
    }

    fn write(&mut self, file: u64, pos: u64, buf: &[u8]) -> VfsResult<usize> {
        let start = pos.min(self.entries[file as usize].as_ref().ok_or(VfsError::BadFd)?.size() as u64) as usize;
        let end = start + buf.len();
        let entry = self.entries[file as usize].as_mut().ok_or(VfsError::BadFd)?;
        let delta = end.saturating_sub(entry.size());
        if self.total_size + delta > self.max_size {
            return Err(VfsError::NoSpace); // REQ_ramfs_write_001: total_size <= max_size
        }
        if end > entry.data.len() {
            entry.data.resize(end, 0);
        }
        entry.data[start..end].copy_from_slice(buf);
        self.total_size += delta; // size' = size + n; total_size' = total_size + n
        Ok(buf.len())
    }

    fn close(&mut self, _file: u64) -> VfsResult<()> {
        Ok(())
    }

    fn mkdir(&mut self, path: &str) -> VfsResult<()> {
        self.insert(path, Entry { data: Vec::new(), kind: FileKind::Dir }).map(|_| ())
    }

    fn stat(&mut self, path: &str) -> VfsResult<Stat> {
        let id = self.lookup(path)?;
        let entry = self.entries[id as usize].as_ref().unwrap();
        Ok(Stat { size: entry.size() as u64, kind: entry.kind })
    }

    fn unlink(&mut self, path: &str) -> VfsResult<()> {
        let id = self.lookup(path)?;
        self.total_size -= self.entries[id as usize].as_ref().unwrap().size(); // total_size' = total_size - size
        self.entries[id as usize] = None; // entries' = (entries \\ {path}) ∪ {0}
        self.names.retain(|(n, _)| n != path);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use alloc::rc::Rc;
    use alloc::string::String;
    use core::cell::RefCell;

    use super::RamFs;
    use vfs_core::{Vfs, VfsError};

    fn mounted_vfs(cap: usize) -> (Vfs, Rc<RefCell<RamFs>>) {
        let ramfs = Rc::new(RefCell::new(RamFs::new(cap)));
        let mut vfs = Vfs::new(8);
        // REQ_ramfs_mount_001: mounted at /tmp and /dev for early boot
        vfs.mount("/tmp", ramfs.clone()).unwrap();
        vfs.mount("/dev", ramfs.clone()).unwrap();
        (vfs, ramfs)
    }

    /// REQ_ramfs_mount_001: both early-boot mount points exist — /tmp (the
    /// volatile store) and /dev (the device namespace).
    #[test]
    fn both_early_boot_mount_points_are_present() {
        let (mut vfs, ramfs) = mounted_vfs(16);
        // /tmp is exercised by every other test; prove /dev opens:
        ramfs.borrow_mut().create_file("/null", b"").unwrap();
        let fd = vfs.open("/dev/null").unwrap();
        vfs.close(fd).unwrap();
        ramfs.borrow_mut().create_file("/check", b"x").unwrap();
        let fd = vfs.open("/tmp/check").unwrap();
        vfs.close(fd).unwrap();
    }

    fn write_file(vfs: &mut Vfs, ramfs: &Rc<RefCell<RamFs>>, path: &str, data: &[u8]) {
        // the tail under /tmp keeps its leading slash
        ramfs.borrow_mut().create_file(path, data).unwrap();
        let mut full = String::from("/tmp");
        full.push_str(path);
        let fd = vfs.open(&full).unwrap();
        vfs.write(fd, data).unwrap();
        vfs.close(fd).unwrap();
    }

    /// REQ_ramfs_write_001: writes account size and the cap rejects overflow.
    #[test]
    fn write_accounts_size_and_enforces_the_cap() {
        let (mut vfs, ramfs) = mounted_vfs(10);
        write_file(&mut vfs, &ramfs, "/a", b"123456");
        assert_eq!(ramfs.borrow().total_size, 6);
        let fd = vfs.open("/tmp/a").unwrap();
        vfs.seek(fd, 6).unwrap();
        let r = vfs.write(fd, b"12345"); // would reach 11 > 10
        assert_eq!(r.unwrap_err().errno(), 28, "ENOSPC when the cap is exceeded");
        assert_eq!(ramfs.borrow().total_size, 6, "cap rejection leaves the store unchanged");
    }

    /// REQ_ramfs_unlink_001: unlink removes the entry and reclaims its bytes.
    #[test]
    fn unlink_reclaims_bytes() {
        let (mut vfs, ramfs) = mounted_vfs(64);
        write_file(&mut vfs, &ramfs, "/f", b"hello");
        assert_eq!(ramfs.borrow().total_size, 5);
        vfs.unlink("/tmp/f").unwrap();
        assert_eq!(ramfs.borrow().total_size, 0, "bytes reclaimed");
        assert_eq!(vfs.open("/tmp/f").unwrap_err(), VfsError::NotFound, "entry removed");
    }

    /// REQ_ramfs_trait_001: ramfs serves reads through the VFS contract.
    #[test]
    fn contract_through_the_vfs_layer() {
        let (mut vfs, ramfs) = mounted_vfs(64);
        write_file(&mut vfs, &ramfs, "/g", b"data");
        let fd = vfs.open("/tmp/g").unwrap();
        let mut buf = [0u8; 2];
        let n = vfs.read(fd, &mut buf).unwrap();
        assert_eq!((n, &buf), (2, b"da"));
        vfs.seek(fd, 0).unwrap();
        let mut buf = [0u8; 4];
        vfs.read(fd, &mut buf).unwrap();
        assert_eq!(&buf, b"data");
    }
}
