//! The network driver core (REQ_drv_net_001): the TX/RX descriptor-ring state
//! machine — a head/tail ring with the submit/complete/reclaim transitions,
//! parameter-injected over a descriptor-table provider, host-testable with no
//! unsafe and no ISA knowledge (the binding supplies the descriptors).

/// A descriptor ring over a depth-sized table of descriptors.
pub struct NetRing<const DEPTH: usize> {
    head: usize,
    tail: usize,
    /// Entries awaiting completion between tail and head (inclusive of tail).
    in_flight: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum NetError {
    RingFull,
    RingEmpty,
}

impl<const DEPTH: usize> NetRing<DEPTH> {
    pub const fn new() -> Self {
        Self { head: 0, tail: 0, in_flight: 0 }
    }

    /// Submit one descriptor (REQ_drv_net_001): advances the head.
    pub fn submit(&mut self) -> Result<usize, NetError> {
        if self.in_flight == DEPTH {
            return Err(NetError::RingFull);
        }
        let slot = self.head;
        self.head = (self.head + 1) % DEPTH;
        self.in_flight += 1;
        Ok(slot)
    }

    /// Complete the oldest descriptor: advances the tail.
    pub fn complete(&mut self) -> Result<usize, NetError> {
        if self.in_flight == 0 {
            return Err(NetError::RingEmpty);
        }
        let slot = self.tail;
        self.tail = (self.tail + 1) % DEPTH;
        self.in_flight -= 1;
        Ok(slot)
    }

    /// The outstanding count (observability for the LIR).
    pub fn in_flight(&self) -> usize {
        self.in_flight
    }

    /// The invariant (REQ_drv_net_001): the ring never exceeds its depth.
    pub fn invariant_holds(&self) -> bool {
        self.in_flight <= DEPTH && self.head < DEPTH && self.tail < DEPTH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// REQ_drv_net_001: submits fill the ring, completions drain it, and the
    /// depth invariant holds across the transitions.
    #[test]
    fn ring_transitions_hold_the_depth_invariant() {
        let mut ring = NetRing::<4>::new();
        for i in 0..4 {
            assert_eq!(ring.submit().unwrap(), i, "slots issue in order");
        }
        assert!(matches!(ring.submit(), Err(NetError::RingFull)), "the full ring rejects");
        assert!(ring.invariant_holds());
        for _ in 0..4 {
            ring.complete().unwrap();
        }
        assert!(matches!(ring.complete(), Err(NetError::RingEmpty)), "the empty ring rejects");
        assert_eq!(ring.in_flight(), 0);
        assert!(ring.invariant_holds());
    }
}
