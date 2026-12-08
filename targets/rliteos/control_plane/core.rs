//! The daemon's control plane (the plan's M2 fourth item — the /tmp control
//! socket's protocol, model-level): the region register/deregister table and
//! the lock lifecycle, driven through the seam's socket-family dispatch —
//! the exact sequence the control_probe exercised on eco2 (R158, 0 failures).
#![no_std]

extern crate alloc;
use alloc::vec::Vec;

/// One registered region (the control-plane entry).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub pid: u32,
    pub vaddr: u64,
    pub size: usize,
}

/// The region lock's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockState {
    Free,
    Held(u32),
}

/// The control plane: the region table + the lock.
pub struct ControlPlane {
    regions: Vec<Region>,
    lock: LockState,
}

impl ControlPlane {
    pub fn new() -> Self {
        Self { regions: Vec::new(), lock: LockState::Free }
    }

    /// Register a region (the probe's step 2): duplicates are rejected.
    pub fn region_register(&mut self, pid: u32, vaddr: u64, size: usize) -> bool {
        if self.regions.iter().any(|r| r.pid == pid && r.vaddr == vaddr) {
            return false;
        }
        self.regions.push(Region { pid, vaddr, size });
        true
    }

    /// Deregister (the probe's step 5): unknown regions are rejected.
    pub fn region_deregister(&mut self, pid: u32, vaddr: u64) -> bool {
        let before = self.regions.len();
        self.regions.retain(|r| !(r.pid == pid && r.vaddr == vaddr));
        self.regions.len() != before
    }

    /// Acquire the region lock (the probe's step 4): non-reentrant.
    pub fn lock_acquire(&mut self, pid: u32) -> bool {
        if self.lock != LockState::Free {
            return false;
        }
        self.lock = LockState::Held(pid);
        true
    }

    /// Release the lock: only the holder may.
    pub fn lock_release(&mut self, pid: u32) -> bool {
        if self.lock != LockState::Held(pid) {
            return false;
        }
        self.lock = LockState::Free;
        true
    }

    /// The registered regions (observability).
    pub fn regions(&self) -> &[Region] {
        &self.regions
    }

    /// The lock state (observability).
    pub fn lock_state(&self) -> LockState {
        self.lock
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The control_probe's sequence (R158): register, duplicate rejection,
    /// lock acquire/release, deregister, duplicate-deregister rejection.
    #[test]
    fn the_control_probe_sequence_passes() {
        let mut cp = ControlPlane::new();
        assert!(cp.region_register(4242, 0x7fff_3000_0000, 2 * 1024 * 1024), "the register succeeds");
        assert!(!cp.region_register(4242, 0x7fff_3000_0000, 2 * 1024 * 1024), "the duplicate register is rejected");
        assert!(cp.lock_acquire(4242));
        assert!(!cp.lock_acquire(999), "the lock is held");
        assert!(cp.lock_release(4242));
        assert!(!cp.lock_release(999), "only the holder releases");
        assert!(cp.region_deregister(4242, 0x7fff_3000_0000));
        assert!(!cp.region_deregister(4242, 0x7fff_3000_0000), "the duplicate deregister is rejected");
        assert!(cp.regions().is_empty());
    }
}
