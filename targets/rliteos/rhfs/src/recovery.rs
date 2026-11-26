//! Recovery layer: read-repair and anti-entropy (`REQ_rhfs_quorum_002`'s
//! repair arm, `REQ_rhfs_anti_entropy_001`).

use alloc::rc::Rc;
use core::cell::RefCell;

use block_bridge::{BlockBackend, BlockId};

use crate::placement::Placement;
use vfs_core::{VfsError, VfsResult};

impl Placement {
    /// Push the winning version to stale replicas, restoring the K-copy
    /// invariant (`REQ_rhfs_quorum_002` read-repair).
    pub fn repair(&mut self, id: BlockId) -> VfsResult<()> {
        let (winner_version, winner_data) = {
            let state = self.state(id)?;
            let winner = state
                .replicas
                .iter()
                .filter(|r| r.present)
                .max_by_key(|r| r.version)
                .map(|r| (r.version, r.data.clone()))
                .ok_or(VfsError::NotFound)?;
            (winner.0, winner.1)
        };
        let state = self.state(id)?;
        for rep in &mut state.replicas {
            if rep.present && rep.version < winner_version {
                let _ = rep.backend.borrow_mut().write(id, &winner_data);
                rep.version = winner_version;
                rep.data = winner_data.clone();
            }
        }
        state.repair_pending = false;
        Ok(())
    }

    /// Provision a replacement replica after a permanent failure
    /// (`REQ_rhfs_anti_entropy_001`: `replicas = K` restored).
    pub fn provision(&mut self, id: BlockId, backend: Rc<RefCell<dyn BlockBackend>>) -> VfsResult<()> {
        let state = self.state(id)?;
        for rep in &mut state.replicas {
            if !rep.present {
                rep.backend = backend;
                rep.present = true;
                return Ok(());
            }
        }
        Err(VfsError::Invalid) // K is already satisfied
    }
}
