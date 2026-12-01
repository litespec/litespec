//! `uffd` — the kernel-side userfaultfd interception core (requirements/userfaultfd.yaml).
//!
//! REQ_uffd_status_001: full UFFD (user-space delegation) is not supportable
//! today — there is no user space, no syscall seam, and no user VMM. What IS
//! implementable is the kernel-side interception core this crate provides:
//!
//! * [`FaultKind`] — missing / minor / write-protect classification
//!   (REQ_uffd_fault_001);
//! * [`UffdRegistry`] — the registered monitored ranges (the future UFFDIO_REGISTER
//!   surface, REQ_uffd_api_001);
//! * [`FaultQueue`] — the state-driven fault queue with no lost events
//!   (REQ_uffd_queue_001);
//! * [`dispatch`] — registered faults are queued, unregistered faults stay on
//!   the kernel path (REQ_uffd_fault_001).
//!
//! The requirement LIR name `fault_queue` is the implementation's observable.

#![no_std]

extern crate alloc;

use alloc::vec::Vec;

/// The fault kinds the kernel intercepts (REQ_uffd_fault_001).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultKind {
    /// The page is absent (demand paging / lazy allocation).
    Missing,
    /// The page is present but its pte was not populated (UFFD minor mode).
    Minor,
    /// The page is present but write-protected (UFFD write-protect mode).
    WriteProtect,
}

/// One intercepted user page fault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fault {
    /// The faulting address.
    pub addr: u64,
    /// The fault kind.
    pub kind: FaultKind,
}

/// The monitored-range registry (the future UFFDIO_REGISTER surface).
pub struct UffdRegistry {
    ranges: Vec<(u64, u64)>,
}

impl UffdRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self { ranges: Vec::new() }
    }

    /// Register a monitored range [start, end). Overlaps are rejected.
    pub fn register(&mut self, start: u64, end: u64) -> Result<(), ()> {
        if start >= end {
            return Err(());
        }
        for &(s, e) in &self.ranges {
            if start < e && end > s {
                return Err(());
            }
        }
        self.ranges.push((start, end));
        Ok(())
    }

    /// Unregister a range; idempotent.
    pub fn unregister(&mut self, start: u64, end: u64) {
        self.ranges.retain(|&(s, e)| !(s == start && e == end));
    }

    /// True when `addr` falls inside a registered range.
    pub fn is_registered(&self, addr: u64) -> bool {
        self.ranges.iter().any(|&(s, e)| addr >= s && addr < e)
    }
}

/// The fault queue (the LIR's `fault_queue` set, with a wake token).
///
/// No-lost-event by construction (REQ_uffd_queue_001): every enqueue sets the
/// token, and the token is only cleared by a drain — a handler that observes
/// the token and drains sees every event that was enqueued before the drain,
/// regardless of interleaving.
pub struct FaultQueue {
    queue: Vec<u64>,
    token: bool,
}

impl FaultQueue {
    /// Create an empty queue with the wake token unset.
    pub fn new() -> Self {
        Self { queue: Vec::new(), token: false }
    }

    /// Enqueue a fault address and set the wake token.
    pub fn enqueue(&mut self, addr: u64) {
        self.queue.push(addr);
        self.token = true;
    }

    /// The wake token state.
    pub fn token(&self) -> bool {
        self.token
    }

    /// Drain all queued addresses and clear the token.
    pub fn drain(&mut self) -> Vec<u64> {
        self.token = false;
        core::mem::take(&mut self.queue)
    }
}

/// How the kernel resolves a fault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// The fault was queued for a user-space handler (registered range).
    Queued,
    /// The fault stays on the kernel's normal path (unregistered range).
    KernelResolved,
}

/// Dispatch one fault (REQ_uffd_fault_001): registered ranges queue for the
/// user-space handler; everything else is resolved in-kernel.
pub fn dispatch(fault: Fault, registry: &UffdRegistry, queue: &mut FaultQueue) -> Resolution {
    if registry.is_registered(fault.addr) {
        queue.enqueue(fault.addr);
        Resolution::Queued
    } else {
        Resolution::KernelResolved
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;
    use super::{dispatch, Fault, FaultKind, FaultQueue, Resolution, UffdRegistry};

    /// REQ_uffd_fault_001: registered faults are queued; unregistered stay on
    /// the kernel path.
    #[test]
    fn dispatch_routes_by_registration() {
        let mut registry = UffdRegistry::new();
        let mut queue = FaultQueue::new();
        registry.register(0x1000, 0x2000).unwrap();

        let queued = dispatch(Fault { addr: 0x1800, kind: FaultKind::Missing }, &registry, &mut queue);
        assert_eq!(queued, Resolution::Queued);
        assert_eq!(queue.drain(), vec![0x1800]);

        let kernel = dispatch(Fault { addr: 0x9000, kind: FaultKind::Minor }, &registry, &mut queue);
        assert_eq!(kernel, Resolution::KernelResolved);
        assert!(queue.drain().is_empty());
    }

    /// REQ_uffd_api_001's register surface: overlaps rejected, unregister idempotent.
    #[test]
    fn registry_semantics() {
        let mut registry = UffdRegistry::new();
        assert!(registry.register(0x1000, 0x2000).is_ok());
        assert!(registry.register(0x1800, 0x2800).is_err(), "overlap rejected");
        assert!(registry.register(0x2000, 0x1000).is_err(), "inverted range rejected");
        assert!(registry.is_registered(0x1fff));
        registry.unregister(0x1000, 0x2000);
        registry.unregister(0x1000, 0x2000); // idempotent
        assert!(!registry.is_registered(0x1fff));
    }

    /// REQ_uffd_queue_001: no fault event is lost between enqueue and wake.
    #[test]
    fn queue_never_loses_events() {
        let mut queue = FaultQueue::new();
        queue.enqueue(0x1000);
        queue.enqueue(0x2000);
        assert!(queue.token(), "enqueue wakes the handler");
        assert_eq!(queue.drain(), vec![0x1000, 0x2000], "drain sees every enqueued event");
        assert!(!queue.token(), "drain clears the token");
        queue.enqueue(0x3000);
        assert!(queue.token());
        assert_eq!(queue.drain(), vec![0x3000]);
    }

    /// The queue is empty-safe: draining an empty queue yields nothing and the
    /// token stays clear.
    #[test]
    fn queue_empty_drain_is_a_noop() {
        let mut queue = FaultQueue::new();
        assert!(!queue.token());
        assert!(queue.drain().is_empty());
        assert!(!queue.token());
    }

    /// A handler loop that follows the token converges: every enqueued fault is
    /// drained, in order, with no event stuck between wake and drain.
    #[test]
    fn handler_loop_converges_without_loss() {
        let mut queue = FaultQueue::new();
        let mut resolved: alloc::vec::Vec<u64> = alloc::vec::Vec::new();
        for addr in [0x1000u64, 0x2000, 0x3000, 0x4000] {
            queue.enqueue(addr);
            if queue.token() {
                resolved.extend(queue.drain());
            }
        }
        assert_eq!(resolved, vec![0x1000, 0x2000, 0x3000, 0x4000], "all faults resolved exactly once");
        assert!(!queue.token(), "queue is quiet after convergence");
        assert!(queue.drain().is_empty());
    }

    /// REQ_uffd_fault_001: every fault kind routes by registration, and
    /// unregistered faults of any kind stay on the kernel path.
    #[test]
    fn dispatch_covers_all_fault_kinds() {
        let mut registry = UffdRegistry::new();
        let mut queue = FaultQueue::new();
        registry.register(0x1000, 0x2000).unwrap();
        registry.register(0x3000, 0x4000).unwrap();
        for (addr, kind) in [
            (0x1500u64, FaultKind::Missing),
            (0x3500, FaultKind::Minor),
            (0x3800, FaultKind::WriteProtect),
            (0x1fff, FaultKind::WriteProtect),
        ] {
            assert_eq!(dispatch(Fault { addr, kind }, &registry, &mut queue), Resolution::Queued);
        }
        assert_eq!(queue.drain(), vec![0x1500, 0x3500, 0x3800, 0x1fff]);
        for kind in [FaultKind::Missing, FaultKind::Minor, FaultKind::WriteProtect] {
            assert_eq!(
                dispatch(Fault { addr: 0x9000, kind }, &registry, &mut queue),
                Resolution::KernelResolved,
                "unregistered faults of every kind stay on the kernel path"
            );
        }
        assert!(queue.drain().is_empty());
    }

    /// Adjacent ranges share a boundary without overlapping; a range touching
    /// either side of a registered range is rejected.
    #[test]
    fn registry_boundary_semantics() {
        let mut registry = UffdRegistry::new();
        registry.register(0x1000, 0x2000).unwrap();
        registry.register(0x2000, 0x3000).unwrap(); // adjacent: half-open, allowed
        assert!(registry.register(0x1fff, 0x2001).is_err(), "straddling overlap rejected");
        assert!(registry.register(0x0fff, 0x1001).is_err(), "left-edge overlap rejected");
        assert!(registry.register(0x2fff, 0x3001).is_err(), "right-edge overlap rejected");
        assert!(registry.is_registered(0x1fff) && registry.is_registered(0x2000) && registry.is_registered(0x2fff));
        registry.unregister(0x1000, 0x2000);
        assert!(!registry.is_registered(0x1fff));
        assert!(registry.is_registered(0x2000), "the adjacent range survives");
    }
}
