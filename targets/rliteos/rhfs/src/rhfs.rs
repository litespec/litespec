//! The RHFS core (`REQ_rhfs_vfs_001`): a standard `FileSystem` implementation
//! whose data path runs through the placement layer (quorum writes, versioned
//! reads) and whose metadata updates are copy-on-write commits.

use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use block_bridge::BlockBackend;
use core::cell::RefCell;
use alloc::rc::Rc;
use vfs_core::{FileKind, FileSystem, Stat, VfsError, VfsResult};

use crate::config::RhfsConfig;
use crate::meta::{FileMeta, MetadataStore};
use crate::placement::Placement;

/// The RHFS file system: placement engine + COW metadata.
pub struct RhFs {
    config: RhfsConfig,
    /// The placement engine (the quorum/typestate observables).
    pub placement: Placement,
    meta: MetadataStore,
}

impl RhFs {
    /// Build RHFS over `config.k` tier-tagged backends.
    pub fn new(config: RhfsConfig, backends: Vec<Rc<RefCell<dyn BlockBackend>>>) -> VfsResult<Self> {
        let placement = Placement::new(config, backends)?;
        Ok(Self { config, placement, meta: MetadataStore::new() })
    }

    /// Create a file and write its contents through the quorum path.
    pub fn create_file(&mut self, path: &str, data: &[u8]) -> VfsResult<()> {
        if self.file_index(path).is_ok() {
            return Err(VfsError::Exists);
        }
        if data.len() as u64 > self.config.max_size as u64 {
            return Err(VfsError::NoSpace);
        }
        let mut blocks = Vec::new();
        for chunk in data.chunks(self.config.block_size) {
            let id = self.placement.allocate(chunk)?;
            if !self.placement.write(id, 1, chunk)? {
                return Err(VfsError::NoSpace); // no persistent quorum → not durable
            }
            self.placement.mark_committed(id)?;
            blocks.push(id);
        }
        let mut files = self.meta.files().to_vec();
        files.push(FileMeta {
            path: path.to_string(),
            blocks,
            size: data.len() as u64,
            kind: FileKind::File,
            removed: false,
        });
        let next = self.meta.next_generation(files);
        self.meta.commit(next); // COW commit (REQ_rhfs_cow_001)
        Ok(())
    }

    fn file_index(&self, path: &str) -> VfsResult<usize> {
        self.meta
            .files()
            .iter()
            .position(|f| f.path == path && !f.removed)
            .ok_or(VfsError::NotFound)
    }

    fn write_internal(&mut self, idx: usize, pos: u64, data: &[u8]) -> VfsResult<usize> {
        let files = self.meta.files();
        let meta = &files[idx];
        let block_size = self.config.block_size as u64;
        let mut done = 0usize;
        let mut pos = pos;
        let mut version_bump = 0u64;
        while done < data.len() {
            let block_index = (pos / block_size) as usize;
            let offset = (pos % block_size) as usize;
            let block = *meta.blocks.get(block_index).ok_or(VfsError::Invalid)?;
            let n = (data.len() - done).min(self.config.block_size - offset);
            let mut tmp = vec![0u8; self.config.block_size];
            let version = self.placement.read(block, &mut tmp)?;
            tmp[offset..offset + n].copy_from_slice(&data[done..done + n]);
            version_bump += 1; // REQ_rhfs_block_001: version' = version + 1
            if !self.placement.write(block, version + version_bump, &tmp)? {
                return Err(VfsError::NoSpace); // no persistent quorum → not durable
            }
            self.placement.mark_committed(block)?; // REQ_rhfs_typestate_001
            pos += n as u64;
            done += n;
        }
        // COW metadata update: new size
        let mut files = self.meta.files().to_vec();
        files[idx].size = files[idx].size.max(pos as u64);
        let next = self.meta.next_generation(files);
        self.meta.commit(next);
        Ok(done)
    }
}

impl FileSystem for RhFs {
    fn open(&mut self, path: &str) -> VfsResult<u64> {
        Ok(self.file_index(path)? as u64)
    }

    fn read(&mut self, file: u64, pos: u64, buf: &mut [u8]) -> VfsResult<usize> {
        let idx = file as usize;
        let block_size = self.config.block_size as u64;
        let files = self.meta.files();
        let meta = &files[idx];
        let mut done = 0usize;
        let mut pos = pos;
        while done < buf.len() && pos < meta.size {
            let block_index = (pos / block_size) as usize;
            let offset = (pos % block_size) as usize;
            let block = *meta.blocks.get(block_index).ok_or(VfsError::Invalid)?;
            let n = (buf.len() - done).min(self.config.block_size - offset).min((meta.size - pos) as usize);
            let mut tmp = vec![0u8; self.config.block_size];
            self.placement.read(block, &mut tmp)?;
            buf[done..done + n].copy_from_slice(&tmp[offset..offset + n]);
            pos += n as u64;
            done += n;
        }
        Ok(done)
    }

    fn write(&mut self, file: u64, pos: u64, buf: &[u8]) -> VfsResult<usize> {
        let idx = file as usize;
        let size = self.meta.files()[idx].size;
        if (pos + buf.len() as u64).max(size) > self.config.max_size as u64 {
            return Err(VfsError::NoSpace);
        }
        self.write_internal(idx, pos, buf)
    }

    fn close(&mut self, _file: u64) -> VfsResult<()> {
        Ok(())
    }

    fn mkdir(&mut self, path: &str) -> VfsResult<()> {
        if self.file_index(path).is_ok() {
            return Err(VfsError::Exists);
        }
        let mut files = self.meta.files().to_vec();
        files.push(FileMeta { path: path.to_string(), blocks: Vec::new(), size: 0, kind: FileKind::Dir, removed: false });
        self.meta.commit(self.meta.next_generation(files));
        Ok(())
    }

    fn stat(&mut self, path: &str) -> VfsResult<Stat> {
        let idx = self.file_index(path)?;
        let meta = &self.meta.files()[idx];
        Ok(Stat { size: meta.size, kind: meta.kind })
    }

    fn unlink(&mut self, path: &str) -> VfsResult<()> {
        let idx = self.file_index(path)?;
        let mut files = self.meta.files().to_vec();
        files[idx].removed = true;
        self.meta.commit(self.meta.next_generation(files));
        Ok(())
    }
}
