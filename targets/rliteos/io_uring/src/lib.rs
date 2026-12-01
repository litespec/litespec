//! `io_uring` — the kernel-side ring core (requirements/io_uring.yaml, Phase V3).
//!
//! REQ_iou_status_001: io_uring support is requirements-first — no syscall
//! seam, no async drivers. What IS implemented here is the ring model,
//! host-testable without user space:
//!
//! * [`Rings`] — fixed-size SQ/CQ with wrapping power-of-two indices
//!   (REQ_iou_ring_001);
//! * submit READ/WRITE/NOP, full-SQ rejection (REQ_iou_submit_001);
//! * exactly one completion per submission, in submission order
//!   (REQ_iou_completion_001 — the LIR's `completed_ops`);
//! * batch submit/drain with nothing stranded (REQ_iou_batch_001 — the LIR's
//!   `batch_drained`).
//!
//! The syscall entry (io_uring_setup/enter) and async driver dispatch stay
//! dormant (REQ_iou_prereq_001).

#![no_std]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

/// The submission op codes (REQ_iou_submit_001).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// Read from a descriptor into a buffer.
    Read { fd: u32, buf: u32, len: u32 },
    /// Write a buffer to a descriptor.
    Write { fd: u32, buf: u32, len: u32 },
    /// No operation (barrier/ordering point).
    Nop,
}

/// One submission queue entry.
#[derive(Debug, Clone, Copy)]
pub struct Sqe {
    pub op: Op,
    pub seqno: u64,
}

/// One completion queue entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cqe {
    pub seqno: u64,
    pub result: u32,
}

/// A fixed-size ring with wrapping head/tail indices.
struct Ring<T: Copy> {
    slots: Vec<Option<T>>,
    head: usize,
    tail: usize,
    mask: usize,
}

impl<T: Copy> Ring<T> {
    fn new(capacity: usize) -> Self {
        assert!(capacity.is_power_of_two(), "capacity must be a power of two");
        Self { slots: vec![None; capacity], head: 0, tail: 0, mask: capacity - 1 }
    }


    fn is_full(&self) -> bool {
        (self.tail - self.head) == self.slots.len()
    }

    fn push(&mut self, item: T) -> bool {
        if self.is_full() {
            return false;
        }
        self.slots[self.tail & self.mask] = Some(item);
        self.tail += 1;
        true
    }

    fn pop(&mut self) -> Option<T> {
        if self.tail == self.head {
            return None;
        }
        let slot = self.head & self.mask;
        let item = self.slots[slot].take();
        self.head += 1;
        item
    }
}

/// The submission/completion ring pair (REQ_iou_ring_001).
pub struct Rings {
    sq: Ring<Sqe>,
    /// Completions pending drain, in submission order.
    pending: Vec<Cqe>,
    /// The LIR's `completed_ops` set — seqnos that produced a completion.
    completed_ops: Vec<u64>,
    /// The LIR's `batch_drained` set — seqnos drained in batch rounds.
    batch_drained: Vec<u64>,
    next_seqno: u64,
}

impl Rings {
    /// Create a ring pair with the given (power-of-two) capacity.
    pub fn new(capacity: usize) -> Self {
        Self {
            sq: Ring::new(capacity),
            pending: Vec::new(),
            completed_ops: Vec::new(),
            batch_drained: Vec::new(),
            next_seqno: 0,
        }
    }

    /// Submit one op. A full SQ rejects (never overwrites); the accepted
    /// submission reserves its completion slot.
    pub fn submit(&mut self, op: Op) -> Result<u64, ()> {
        let seqno = self.next_seqno;
        if !self.sq.push(Sqe { op, seqno }) {
            return Err(());
        }
        self.next_seqno += 1;
        Ok(seqno)
    }

    /// Complete one submission (exactly one completion per submission).
    pub fn complete(&mut self, seqno: u64, result: u32) -> bool {
        // Reject completions that were never submitted or already completed.
        if seqno >= self.next_seqno || self.completed_ops.contains(&seqno) {
            return false;
        }
        self.pending.push(Cqe { seqno, result });
        self.completed_ops.push(seqno);
        true
    }

    /// Drain the completion queue (batch round — REQ_iou_batch_001): returns
    /// every pending completion in SUBMISSION order and frees the matching
    /// SQ slots; nothing is stranded between rounds.
    pub fn drain(&mut self) -> Vec<Cqe> {
        self.pending.sort_by_key(|cqe| cqe.seqno);
        let mut out = Vec::new();
        for cqe in self.pending.drain(..) {
            self.sq.pop(); // the submission slot frees when its completion is consumed
            self.batch_drained.push(cqe.seqno);
            out.push(cqe);
        }
        out
    }

    /// The `completed_ops` observable (LIR traceability).
    pub fn completed_ops(&self) -> &[u64] {
        &self.completed_ops
    }

    /// The `batch_drained` observable (LIR traceability).
    pub fn batch_drained(&self) -> &[u64] {
        &self.batch_drained
    }
}

#[cfg(test)]
mod tests {
    use super::{Op, Rings};
    use alloc::vec::Vec;

    /// REQ_iou_ring_001: indices wrap at the power-of-two capacity.
    #[test]
    fn rings_wrap() {
        let mut rings = Rings::new(4);
        for _ in 0..4 {
            rings.submit(Op::Nop).unwrap();
        }
        assert!(rings.submit(Op::Nop).is_err(), "full SQ rejects");
        for seqno in 0..4 {
            assert!(rings.complete(seqno, 0));
        }
        assert_eq!(rings.drain().len(), 4, "all completions drained");
        assert!(rings.submit(Op::Nop).is_ok(), "wrapped ring accepts again");
    }

    /// REQ_iou_submit_001: a full SQ rejects, never overwrites.
    #[test]
    fn full_sq_rejects() {
        let mut rings = Rings::new(2);
        assert!(rings.submit(Op::Read { fd: 1, buf: 0x100, len: 64 }).is_ok());
        assert!(rings.submit(Op::Write { fd: 2, buf: 0x200, len: 64 }).is_ok());
        assert!(rings.submit(Op::Nop).is_err(), "third submission rejected");
        assert_eq!(rings.completed_ops().len(), 0);
    }

    /// REQ_iou_completion_001: exactly one completion per submission, in
    /// submission order; duplicates are rejected.
    #[test]
    fn one_completion_per_submission_ordered() {
        let mut rings = Rings::new(8);
        let a = rings.submit(Op::Nop).unwrap();
        let b = rings.submit(Op::Nop).unwrap();
        assert!(rings.complete(b, 1), "out-of-order completion accepted");
        assert!(rings.complete(a, 0));
        assert!(!rings.complete(a, 9), "duplicate completion rejected");
        let drained = rings.drain();
        assert_eq!(drained.len(), 2);
        assert_eq!(drained[0].seqno, a, "completion order equals submission order");
        assert_eq!(drained[1].seqno, b);
        assert!(rings.drain().is_empty(), "quiet after drain");
    }

    /// REQ_iou_batch_001: a batch drains fully — nothing stranded between
    /// rounds.
    #[test]
    fn batch_drains_fully() {
        let mut rings = Rings::new(8);
        let mut seqnos = Vec::new();
        for _ in 0..6 {
            seqnos.push(rings.submit(Op::Nop).unwrap());
        }
        for (i, seqno) in seqnos.iter().enumerate() {
            assert!(rings.complete(*seqno, i as u32));
        }
        let drained = rings.drain();
        assert_eq!(drained.len(), 6, "the batch drained every completion");
        assert_eq!(rings.batch_drained().len(), 6);
        assert!(rings.drain().is_empty(), "nothing stranded after the batch");
    }
}
