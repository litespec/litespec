//! The placement layer — block → replicas with quorum voting
//! (`REQ_rhfs_quorum_001`/`002`, `REQ_rhfs_typestate_001`,
//! `REQ_rhfs_persist_001`). This is the initial verification target of
//! `REQ_rhfs_progressive_001` (block-bridge → placement).
//!
//! The requirement LIR names are the implementation observables:
//! `w_persisted`, `acked`, `r_acks`, `repair_pending`, `committed`.

use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use block_bridge::{BlockBackend, BlockId, Tier};

use crate::config::RhfsConfig;
use crate::tiering::tier_plan;
use vfs_core::{VfsError, VfsResult};

/// One replica slot: the backend handle, its tier, presence, and the replica's
/// own copy of version + data (the host model of replica state).
pub struct Replica {
    pub(crate) backend: Rc<RefCell<dyn BlockBackend>>,
    persistent: bool,
    pub(crate) present: bool,
    pub(crate) version: u64,
    pub(crate) data: Vec<u8>,
}

/// Per-block placement state.
pub struct BlockState {
    pub(crate) replicas: Vec<Replica>,
    /// Persistent acknowledgements of the pending write (`w_persisted`).
    pub w_persisted: u32,
    /// Whether the write was acknowledged (`acked`).
    pub acked: bool,
    /// Whether the metadata committed the block (`committed`).
    pub committed: bool,
    /// Replica responses of the last read (`r_acks`).
    pub r_acks: u32,
    /// A read-repair is pending (`repair_pending`).
    pub repair_pending: bool,
}

/// The placement engine: K replicas per block over tier-tagged backends.
pub struct Placement {
    config: RhfsConfig,
    backends: Vec<Rc<RefCell<dyn BlockBackend>>>,
    pub(crate) blocks: Vec<BlockState>,
}

impl Placement {
    /// Build the placement engine over `config.k` backends; requires at least
    /// W persistent backends (REQ_rhfs_persist_001, tiering.rs).
    pub fn new(config: RhfsConfig, backends: Vec<Rc<RefCell<dyn BlockBackend>>>) -> VfsResult<Self> {
        let persistent = backends
            .iter()
            .filter(|b| b.borrow().tier() == Tier::PersistentSlow)
            .count() as u32;
        tier_plan(&config, persistent)?;
        Ok(Self { config, backends, blocks: Vec::new() })
    }

    /// Allocate a new block with K empty replicas.
    pub fn allocate(&mut self, data: &[u8]) -> VfsResult<BlockId> {
        let replicas = self
            .backends
            .iter()
            .map(|b| Replica {
                persistent: b.borrow().tier() == Tier::PersistentSlow,
                backend: Rc::clone(b),
                present: true,
                version: 0,
                data: data.to_vec(),
            })
            .collect();
        let id = BlockId(self.blocks.len() as u32);
        self.blocks.push(BlockState {
            replicas,
            w_persisted: 0,
            acked: false,
            committed: false,
            r_acks: 0,
            repair_pending: false,
        });
        Ok(id)
    }

    pub(crate) fn state(&mut self, id: BlockId) -> VfsResult<&mut BlockState> {
        self.blocks.get_mut(id.0 as usize).ok_or(VfsError::Invalid)
    }

    /// Write a versioned block to all live replicas; acknowledge only after W
    /// **persistent** replicas persisted it (`REQ_rhfs_quorum_001`,
    /// `REQ_rhfs_persist_001`: volatile acks never count).
    pub fn write(&mut self, id: BlockId, version: u64, data: &[u8]) -> VfsResult<bool> {
        let w_quorum = self.config.w;
        let mut w_persisted = 0u32;
        let mut ok = false;
        {
            let state = self.state(id)?;
            for rep in &mut state.replicas {
                if !rep.present {
                    continue;
                }
                let n = rep.backend.borrow_mut().write(id, data).unwrap_or(0);
                if n == data.len() {
                    rep.version = version;
                    rep.data.clear();
                    rep.data.extend_from_slice(data);
                    if rep.persistent {
                        w_persisted += 1;
                    }
                    ok = true;
                }
            }
            state.w_persisted = w_persisted;
            state.acked = w_persisted >= w_quorum; // guard w_persisted >= W; acked' = true
            state.committed = false; // a new write invalidates any prior commit
        }
        Ok(ok && self.blocks[id.0 as usize].acked)
    }

    /// Read: query up to R replicas, take the highest version, and flag a
    /// pending repair when a stale replica was observed (`REQ_rhfs_quorum_002`).
    pub fn read(&mut self, id: BlockId, buf: &mut [u8]) -> VfsResult<u64> {
        let r_quorum = self.config.r;
        let mut r_acks = 0u32;
        let mut stale = false;
        let mut winner: Option<(u64, Vec<u8>)> = None;
        {
            let state = self.state(id)?;
            // pass 1: query up to R replicas
            let mut versions: Vec<(u64, Vec<u8>)> = Vec::new();
            for rep in &state.replicas {
                if !rep.present || r_acks >= r_quorum {
                    continue;
                }
                r_acks += 1; // guard r_acks >= R
                versions.push((rep.version, rep.data.clone()));
            }
            // pass 2: winner = max version; any lower version is stale
            if let Some(max) = versions.iter().map(|(v, _)| *v).max() {
                for (v, _) in &versions {
                    if *v < max {
                        stale = true;
                    }
                }
                winner = versions.into_iter().find(|(v, _)| *v == max).map(|(_, d)| (max, d));
            }
            state.r_acks = r_acks;
            state.repair_pending = stale; // repair_pending' = true
        }
        match winner {
            Some((version, data)) => {
                let n = buf.len().min(data.len());
                buf[..n].copy_from_slice(&data[..n]);
                Ok(version) // returned' = max_version(replicas)
            }
            None => Err(VfsError::NotFound),
        }
    }

    /// Mark the block Committed — only after the persistent quorum
    /// (`REQ_rhfs_typestate_001`: `committed implies w_persisted >= W`).
    pub fn mark_committed(&mut self, id: BlockId) -> VfsResult<()> {
        let w_quorum = self.config.w;
        let state = self.state(id)?;
        if state.w_persisted < w_quorum {
            return Err(VfsError::Invalid); // guard w_persisted >= W
        }
        state.committed = true; // committed' = true
        Ok(())
    }
}
