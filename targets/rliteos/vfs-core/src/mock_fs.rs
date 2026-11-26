//! Host-side `FileSystem` mock for the rliteos-vfs-test contract suite
//! (`REQ_vfs_test_001`): a tiny in-memory store.

use alloc::string::ToString;
use alloc::vec::Vec;

use crate::fs::{FileKind, FileSystem, Stat};
use crate::{VfsError, VfsResult};

struct Entry {
    data: Vec<u8>,
    kind: FileKind,
}

/// A small in-memory file system with stable file ids.
pub struct MockFs {
    entries: Vec<Option<Entry>>,
    names: Vec<(alloc::string::String, usize)>,
}

impl MockFs {
    /// Create an empty mock file system.
    pub fn new() -> Self {
        Self { entries: Vec::new(), names: Vec::new() }
    }

    fn lookup(&self, path: &str) -> VfsResult<usize> {
        let id = self
            .names
            .iter()
            .find(|(n, _)| n == path)
            .map(|(_, id)| *id)
            .ok_or(VfsError::NotFound)?;
        if self.entries[id].is_none() {
            return Err(VfsError::NotFound);
        }
        Ok(id)
    }

    fn insert(&mut self, path: &str, entry: Entry) -> VfsResult<u64> {
        if self.lookup(path).is_ok() {
            return Err(VfsError::Exists);
        }
        let id = self.entries.len();
        self.entries.push(Some(entry));
        self.names.push((path.to_string(), id));
        Ok(id as u64)
    }
}

impl MockFs {
    /// Create (or overwrite) a regular file with the given contents.
    pub fn create_file(&mut self, path: &str, data: &[u8]) -> VfsResult<()> {
        if let Ok(id) = self.lookup(path) {
            let entry = self.entries[id].as_mut().unwrap();
            entry.data.clear();
            entry.data.extend_from_slice(data);
            return Ok(());
        }
        self.insert(path, Entry { data: data.to_vec(), kind: FileKind::File }).map(|_| ())
    }
}

impl FileSystem for MockFs {
    fn open(&mut self, path: &str) -> VfsResult<u64> {
        Ok(self.lookup(path)? as u64)
    }

    fn read(&mut self, file: u64, pos: u64, buf: &mut [u8]) -> VfsResult<usize> {
        let entry = self.entries[file as usize].as_ref().ok_or(VfsError::BadFd)?;
        let start = pos.min(entry.data.len() as u64) as usize;
        let n = buf.len().min(entry.data.len() - start);
        buf[..n].copy_from_slice(&entry.data[start..start + n]);
        Ok(n)
    }

    fn write(&mut self, file: u64, pos: u64, buf: &[u8]) -> VfsResult<usize> {
        let entry = self.entries[file as usize].as_mut().ok_or(VfsError::BadFd)?;
        let start = pos.min(entry.data.len() as u64) as usize;
        let end = start + buf.len();
        if end > entry.data.len() {
            entry.data.resize(end, 0);
        }
        entry.data[start..end].copy_from_slice(buf);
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
        let entry = self.entries[id].as_ref().unwrap();
        Ok(Stat { size: entry.data.len() as u64, kind: entry.kind })
    }

    fn unlink(&mut self, path: &str) -> VfsResult<()> {
        let id = self.lookup(path)?;
        self.entries[id] = None;
        self.names.retain(|(n, _)| n != path);
        Ok(())
    }
}

