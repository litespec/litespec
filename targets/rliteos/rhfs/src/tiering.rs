//! Tiering policy (`REQ_rhfs_tiering_001`): the replica-slot tier assignment.
//! At least W slots must be persistent for the write quorum to be
//! satisfiable (`REQ_rhfs_persist_001`).

use alloc::vec;
use alloc::vec::Vec;

use block_bridge::Tier;

use crate::config::RhfsConfig;
use vfs_core::{VfsError, VfsResult};

/// Compute the per-slot tier plan: the first `persistent_count` slots are
/// `PersistentSlow`, the rest `VolatileFast`; requires
/// `persistent_count >= W` (otherwise the write quorum is unsatisfiable).
pub fn tier_plan(config: &RhfsConfig, persistent_count: u32) -> VfsResult<Vec<Tier>> {
    if persistent_count < config.w {
        return Err(VfsError::Invalid); // fewer than W persistent tiers cannot satisfy the write quorum
    }
    let mut plan = vec![Tier::VolatileFast; config.k as usize];
    for slot in plan.iter_mut().take(persistent_count.min(config.k) as usize) {
        *slot = Tier::PersistentSlow;
    }
    Ok(plan)
}
