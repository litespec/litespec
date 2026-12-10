//! `uffd` — the kernel-side userfaultfd interception core (requirements/userfaultfd.yaml).
//!
//! Full UFFD (user-space delegation) is not supportable
//! today — there is no user space, no syscall seam, and no user VMM. What IS
//! implementable is the kernel-side interception core this crate provides:
//!
//! * [`FaultKind`] — missing / minor / write-protect classification
//! * [`UffdRegistry`] — the registered monitored ranges (the future UFFDIO_REGISTER
//!   surface);
//! * [`FaultQueue`] — the state-driven fault queue with no lost events
//! * [`dispatch`] — registered faults are queued, unregistered faults stay on
//!   the kernel path.
//!
//! The requirement LIR name `fault_queue` is the implementation's observable.

#![no_std]

extern crate alloc;
extern crate rliteos_vmm as vmm;

use alloc::vec::Vec;

/// The fault kinds the kernel intercepts.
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
/// No-lost-event by construction: every enqueue sets the
/// token, and the token is only cleared by a drain — a handler that observes
/// the token and drains sees every event that was enqueued before the drain,
/// regardless of interleaving.
/// The KV offload: the KV page beyond the residency
/// window drops the resident mapping and queues the fault for the handler.
pub fn kv_evict(reg: &mut UffdRegistry, queue: &mut FaultQueue, addr: u64, window_end: u64) -> bool {
    if addr < window_end {
        return false; // within the window: stays resident
    }
    reg.unregister(addr, addr + 0x1000);
    queue.enqueue(addr);
    true
}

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

/// Dispatch one fault: registered ranges queue for the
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
    use super::*;

    /// The beyond-window page evicts; the within-window
    /// page stays resident.
    #[test]
    fn kv_offload_window_semantics() {
        let mut reg = UffdRegistry::new();
        let mut queue = FaultQueue::new();
        reg.register(0x4000, 0x5000).unwrap(); // the beyond-window KV page
        reg.register(0x2000, 0x3000).unwrap(); // the within-window KV page
        // beyond the 0x3000 window: the eviction
        assert!(kv_evict(&mut reg, &mut queue, 0x4000, 0x3000), "the beyond-window page evicts");
        assert!(!reg.is_registered(0x4000), "the mapping dropped");
        assert!(queue.token(), "the fault queued for the handler");
        // within the window: stays resident
        assert!(!kv_evict(&mut reg, &mut queue, 0x2000, 0x3000), "the within-window page stays");
        assert!(reg.is_registered(0x2000), "still resident");
    }

    use alloc::vec;
    use super::{dispatch, BatchResolution, Fault, FaultKind, FaultQueue, Handler, Resolution, UffdRegistry};

    /// Registered faults are queued; unregistered stay on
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

    /// 's register surface: overlaps rejected, unregister idempotent.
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

    /// No fault event is lost between enqueue and wake.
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

    /// The batch drains fully — every fault is resolved
    /// (COPY from staging for registered missing faults) or returned to the
    /// kernel path for unregistered ones, with none lost.
    #[test]
    fn batch_handler_drains_without_loss() {
        let mut registry = UffdRegistry::new();
        let mut queue = FaultQueue::new();
        let mut page_table = vmm::PageTable::new();
        registry.register(0x1000, 0x2000).unwrap();
        queue.enqueue(0x1500); // registered
        queue.enqueue(0x3000); // unregistered
        let mut resolved = alloc::vec::Vec::new();
        let results = Handler { queue: &mut queue, registry: &registry, page_table: &mut page_table }
           .handle_batch(&mut resolved);
        assert_eq!(results.len(), 2, "both drained faults resolved");
        assert!(matches!(results[0], BatchResolution::Copied { frame: 0xF000 }));
        assert_eq!(results[1], BatchResolution::KernelResolved);
        assert_eq!(resolved, vec![0x1500, 0x3000], "every drained fault recorded");
        assert!(!queue.token() && queue.drain().is_empty(), "queue quiet after the batch");
    }

    /// + : MOVE resolution preserves the
    /// frame identity; a source without a frame falls back to COPY.
    #[test]
    fn batch_move_preserves_frame_identity() {
        let mut registry = UffdRegistry::new();
        let mut queue = FaultQueue::new();
        let mut page_table = vmm::PageTable::new();
        registry.register(0x1000, 0x3000).unwrap();
        page_table.map(0x1000, 0xABC, false);
        let mut resolved = alloc::vec::Vec::new();
        let moved = Handler { queue: &mut queue, registry: &registry, page_table: &mut page_table }
           .resolve_move(0x2000, 0x1000, &mut resolved);
        assert_eq!(moved, BatchResolution::Moved { dst: 0x2000, src: 0x1000 });
        assert_eq!(page_table.translate(0x2000).unwrap().frame, 0xABC, "frame identity preserved");
        let fallback = Handler { queue: &mut queue, registry: &registry, page_table: &mut page_table }
           .resolve_move(0x2500, 0x9999, &mut resolved);
        assert!(matches!(fallback, BatchResolution::Copied { frame: 0xF000 }));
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

    /// Every fault kind routes by registration, and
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

/// Resolution chosen for one batch entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchResolution {
    /// Resolved by COPY (a staging frame installed).
    Copied { frame: u64 },
    /// Resolved by ZEROPAGE.
    Zeroed { frame: u64 },
    /// Resolved by MOVE (dst inherits src's frame, zero copy).
    Moved { dst: u64, src: u64 },
    /// Not registered — back to the kernel path.
    KernelResolved,
}

/// The kernel-side UFFD batch handler.
///
/// Drains the wake-token queue in ONE batch and resolves each fault through
/// the VMM: registered missing faults are COPY/ZEROPAGE-resolved from a
/// staging frame, MOVE candidates go through the VMM's zero-copy remap, and
/// unregistered faults return to the kernel path. No fault is lost across the
/// batch (the token discipline of `FaultQueue` guarantees it).
pub struct Handler<'a> {
    pub queue: &'a mut FaultQueue,
    pub registry: &'a UffdRegistry,
    pub page_table: &'a mut vmm::PageTable,
}

impl Handler<'_> {
    /// The next staging frame (deterministic for the host model).
    fn staging_frame(&self) -> u64 {
        0xF000
    }

    /// Process one batch: drain and resolve every queued fault.
    pub fn handle_batch(&mut self, batch_resolved: &mut Vec<u64>) -> Vec<BatchResolution> {
        let addrs = self.queue.drain();
        let mut out = Vec::new();
        for addr in addrs {
            let resolution = if self.registry.is_registered(addr) {
                match vmm::classify(self.page_table, addr) {
                    vmm::FaultKind::Present => BatchResolution::KernelResolved,
                    _ => {
                        let frame = self.staging_frame();
                        self.page_table.map(addr, frame, false);
                        BatchResolution::Copied { frame }
                    }
                }
            } else {
                BatchResolution::KernelResolved
            };
            out.push(resolution);
            batch_resolved.push(addr);
        }
        out
    }

    /// MOVE resolution for a drained fault: dst inherits src's frame with
    /// zero copy; falls back to COPY when the source has no frame.
    pub fn resolve_move(&mut self, dst: u64, src: u64, batch_resolved: &mut Vec<u64>) -> BatchResolution {
        if self.page_table.r#move(dst, src) {
            batch_resolved.push(dst);
            BatchResolution::Moved { dst, src }
        } else {
            let frame = self.staging_frame();
            self.page_table.map(dst, frame, false);
            batch_resolved.push(dst);
            BatchResolution::Copied { frame }
        }
    }
}



