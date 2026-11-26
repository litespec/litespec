//! RHFS configuration (`REQ_rhfs_config_001`, `REQ_rhfs_repl_001`): K, W, R
//! with the quorum inequality enforced at construction time.

use vfs_core::VfsError;
use vfs_core::VfsResult;

/// The replication/quorum configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RhfsConfig {
    /// Replication factor (K >= 3 by default, REQ_rhfs_repl_001).
    pub k: u32,
    /// Write quorum.
    pub w: u32,
    /// Read quorum.
    pub r: u32,
    /// Block size in bytes.
    pub block_size: usize,
    /// Store cap in bytes.
    pub max_size: usize,
}

impl RhfsConfig {
    /// Construct a configuration; rejects `W + R <= K` (`REQ_rhfs_config_001`).
    pub fn new(k: u32, w: u32, r: u32, block_size: usize, max_size: usize) -> VfsResult<Self> {
        if w + r <= k {
            return Err(VfsError::Invalid); // REQ_rhfs_config_001: W + R > K enforced at runtime
        }
        Ok(Self { k, w, r, block_size, max_size })
    }
}

