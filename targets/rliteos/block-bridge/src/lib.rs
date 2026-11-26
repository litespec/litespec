//! `block-bridge` (crate `rliteos-fs-block-bridge`) — the BlockBackend
//! abstraction (REQ_block_bridge_001): uniformly wraps driver-domain Mem and
//! SSD handles into one block-device trait, explicitly tagged with tier
//! identifiers (REQ_rhfs_tier_001: `Tier::VolatileFast`, `Tier::PersistentSlow`).

#![no_std]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

/// The storage tier a backend belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// Memory-backed volatile storage (ramfs-class devices).
    VolatileFast,
    /// Persistent storage (SSD-class devices).
    PersistentSlow,
}

/// An opaque block number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct BlockId(pub u32);

/// Block-device errors (driver-facing; mapped to VFS errno by consumers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockError {
    /// The block does not exist on this backend.
    Unavailable,
    /// The request is malformed (size mismatch).
    Invalid,
}

/// Block result alias.
pub type BlockResult<T> = Result<T, BlockError>;

/// The uniform block-device surface RHFS's placement layer uses.
pub trait BlockBackend {
    /// The tier this backend belongs to (`REQ_rhfs_persist_001` depends on it:
    /// only `PersistentSlow` acknowledgements count toward W).
    fn tier(&self) -> Tier;

    /// Read a block's bytes.
    fn read(&mut self, id: BlockId, buf: &mut [u8]) -> BlockResult<usize>;

    /// Write a block's bytes.
    fn write(&mut self, id: BlockId, buf: &[u8]) -> BlockResult<usize>;

    /// True when the backend holds this block.
    fn contains(&self, id: BlockId) -> bool;
}

/// Host-side in-memory backend (the Mem/SSD stand-in for conformance tests).
pub struct MemBackend {
    tier: Tier,
    block_size: usize,
    blocks: Vec<Option<Vec<u8>>>,
}

impl MemBackend {
    /// Create a backend of the given tier holding `n_blocks` zeroed blocks.
    pub fn new(tier: Tier, n_blocks: usize, block_size: usize) -> Self {
        Self {
            tier,
            block_size,
            blocks: (0..n_blocks).map(|_| Some(vec![0u8; block_size])).collect(),
        }
    }

    /// Simulate device failure of one block.
    pub fn drop_block(&mut self, id: BlockId) {
        if let Some(slot) = self.blocks.get_mut(id.0 as usize) {
            *slot = None;
        }
    }
}

impl BlockBackend for MemBackend {
    fn tier(&self) -> Tier {
        self.tier
    }

    fn read(&mut self, id: BlockId, buf: &mut [u8]) -> BlockResult<usize> {
        let slot = self.blocks.get(id.0 as usize).and_then(|b| b.as_ref()).ok_or(BlockError::Unavailable)?;
        let n = buf.len().min(slot.len());
        buf[..n].copy_from_slice(&slot[..n]);
        Ok(n)
    }

    fn write(&mut self, id: BlockId, buf: &[u8]) -> BlockResult<usize> {
        let slot = self.blocks.get_mut(id.0 as usize).and_then(|b| b.as_mut()).ok_or(BlockError::Unavailable)?;
        let n = buf.len().min(self.block_size);
        slot[..n].copy_from_slice(&buf[..n]);
        Ok(n)
    }

    fn contains(&self, id: BlockId) -> bool {
        self.blocks.get(id.0 as usize).map(|b| b.is_some()).unwrap_or(false)
    }
}
