//! `resource-limits` — the memlock-style resource-limit registry.
//!
//! Phase V5 quick win of the host-feature roadmap: Virthub (and any pinning
//! workload) needs a raised RLIMIT_MEMLOCK, so the kernel needs a limit
//! registry. Pure bookkeeping, host-testable, no user space required.

#![no_std]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

/// The limits the kernel tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resource {
    /// Pinned memory (RLIMIT_MEMLOCK semantics).
    Memlock,
    /// Open descriptors.
    Fds,
}

/// One limit entry: a cap and the current usage.
#[derive(Debug, Clone, Copy)]
pub struct Limit {
    pub cap: u64,
    pub used: u64,
}

/// The resource-limit registry.
pub struct Limits {
    entries: BTreeMap<&'static str, (Resource, Limit)>,
}

impl Limits {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self { entries: BTreeMap::new() }
    }

    /// Install a limit (idempotent set; usage resets).
    pub fn set(&mut self, id: &'static str, resource: Resource, cap: u64) {
        self.entries.insert(id, (resource, Limit { cap, used: 0 }));
    }

    /// Account usage against a limit; false when the cap would be exceeded.
    pub fn acquire(&mut self, id: &str, amount: u64) -> bool {
        let Some((_, limit)) = self.entries.get_mut(id) else {
            return false;
        };
        if limit.used.saturating_add(amount) > limit.cap {
            return false;
        }
        limit.used += amount;
        true
    }

    /// Release usage (never underflows).
    pub fn release(&mut self, id: &str, amount: u64) {
        if let Some((_, limit)) = self.entries.get_mut(id) {
            limit.used = limit.used.saturating_sub(amount);
        }
    }

    /// The current usage against an id.
    pub fn used(&self, id: &str) -> Option<u64> {
        self.entries.get(id).map(|(_, limit)| limit.used)
    }

    /// The remaining headroom.
    pub fn headroom(&self, id: &str) -> Option<u64> {
        self.entries.get(id).map(|(_, limit)| limit.cap - limit.used)
    }

    /// Snapshot of all ids (diagnostics).
    pub fn ids(&self) -> Vec<&'static str> {
        self.entries.keys().copied().collect()
    }
}

/// One resource the kernel tracks, keyed by owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemlockAccount {
    pub pinned: u64,
}

/// Per-owner pinned-memory accounting on top of the registry.
pub struct Pinning {
    accounts: BTreeMap<String, MemlockAccount>,
}

impl Pinning {
    /// Create an empty accounting table.
    pub fn new() -> Self {
        Self { accounts: BTreeMap::new() }
    }

    /// Record pinned bytes for an owner (saturating).
    pub fn pin(&mut self, owner: &str, bytes: u64) {
        let entry = self.accounts.entry(owner.into()).or_insert(MemlockAccount { pinned: 0 });
        entry.pinned = entry.pinned.saturating_add(bytes);
    }

    /// Release pinned bytes for an owner.
    pub fn unpin(&mut self, owner: &str, bytes: u64) {
        if let Some(entry) = self.accounts.get_mut(owner) {
            entry.pinned = entry.pinned.saturating_sub(bytes);
        }
    }

    /// Pinned bytes for an owner.
    pub fn pinned(&self, owner: &str) -> u64 {
        self.accounts.get(owner).map(|a| a.pinned).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::{Limits, Pinning, Resource};

    /// The memlock cap holds: usage can never exceed it, and release frees
    /// headroom.
    #[test]
    fn memlock_cap_holds() {
        let mut limits = Limits::new();
        limits.set("memlock", Resource::Memlock, 1024);
        assert!(limits.acquire("memlock", 512));
        assert!(limits.acquire("memlock", 512));
        assert!(!limits.acquire("memlock", 1), "cap exceeded");
        assert_eq!(limits.used("memlock"), Some(1024));
        limits.release("memlock", 512);
        assert_eq!(limits.headroom("memlock"), Some(512));
        assert!(limits.acquire("memlock", 512));
    }

    /// Unknown ids are rejected, not silently allowed.
    #[test]
    fn unknown_id_rejected() {
        let mut limits = Limits::new();
        assert!(!limits.acquire("nope", 1));
        assert_eq!(limits.used("nope"), None);
    }

    /// Release never underflows.
    #[test]
    fn release_never_underflows() {
        let mut limits = Limits::new();
        limits.set("fds", Resource::Fds, 8);
        limits.release("fds", 1000);
        assert_eq!(limits.used("fds"), Some(0));
    }

    /// Per-owner pinning accounts correctly.
    #[test]
    fn pinning_accounts_per_owner() {
        let mut pinning = Pinning::new();
        pinning.pin("node-1", 4096);
        pinning.pin("node-2", 8192);
        pinning.unpin("node-1", 1024);
        assert_eq!(pinning.pinned("node-1"), 3072);
        assert_eq!(pinning.pinned("node-2"), 8192);
        assert_eq!(pinning.pinned("node-3"), 0);
    }
}
