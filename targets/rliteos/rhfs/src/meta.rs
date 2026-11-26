//! Metadata layer (`REQ_rhfs_meta_001`, `REQ_rhfs_cow_001`): a stateless,
//! copy-on-write metadata store. Commits replace the whole state only with a
//! fully built next state — recovery observes a valid old state or a valid
//! new state, never a half-written one.

use alloc::string::String;
use alloc::vec::Vec;

use block_bridge::BlockId;
use vfs_core::FileKind;

/// One file or directory entry.
#[derive(Debug, Clone)]
pub struct FileMeta {
    /// The entry path.
    pub path: String,
    /// The file's blocks, in order.
    pub blocks: Vec<BlockId>,
    /// The entry size in bytes.
    pub size: u64,
    /// The entry kind.
    pub kind: FileKind,
    /// Soft-removed (unlinked) — the index stays stable for open handles.
    pub removed: bool,
}

/// A metadata generation (the COW unit).
#[derive(Debug, Clone)]
pub struct Metadata {
    /// The generation counter, raised on every commit.
    pub generation: u64,
    /// The entries.
    pub files: Vec<FileMeta>,
}

/// The copy-on-write metadata store (`REQ_rhfs_cow_001`).
pub struct MetadataStore {
    current: Metadata,
}

impl MetadataStore {
    /// Create an empty store at generation 0.
    pub fn new() -> Self {
        Self { current: Metadata { generation: 0, files: Vec::new() } }
    }

    /// The current generation.
    pub fn generation(&self) -> u64 {
        self.current.generation
    }

    /// The current entries.
    pub fn files(&self) -> &[FileMeta] {
        &self.current.files
    }

    /// Commit a fully built next state (atomic COW replacement).
    pub fn commit(&mut self, next: Metadata) {
        self.current = next;
    }

    /// Build the next generation from the current entries (COW helper).
    pub fn next_generation(&self, files: Vec<FileMeta>) -> Metadata {
        Metadata { generation: self.current.generation + 1, files }
    }
}
