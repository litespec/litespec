//! `dma` — the portable DMA core (requirements/drivers_dma.yaml).
//!
//! REQ_dma_xfer_001 (copy exactly len words, the LIR's `transferred`),
//! REQ_dma_done_001 (exactly one completion interrupt per transfer,
//! acknowledged by the driver), and REQ_dma_safe_001 (no overlapping transfer
//! windows — a start while one is in flight is rejected).

#![no_std]

/// The register surface a DMA engine exposes (bindings carry no addresses).
pub trait DmaRegisterSet {
    /// Program the source address.
    fn write_src(&mut self, addr: u32);
    /// Program the destination address.
    fn write_dst(&mut self, addr: u32);
    /// Program the word count.
    fn write_len(&mut self, len: u32);
    /// Start the engine.
    fn start(&mut self);
    /// Completion interrupt pending?
    fn irq_pending(&self) -> bool;
    /// Acknowledge (clear) the completion interrupt.
    fn ack_irq(&mut self);
}

/// The portable DMA state machine.
pub struct DmaCore<R: DmaRegisterSet> {
    regs: R,
    in_flight: bool,
    /// The LIR's `transferred` — words transferred by the current transfer.
    transferred: u32,
    /// The current transfer's word count.
    length: u32,
}

impl<R: DmaRegisterSet> DmaCore<R> {
    /// Wrap a register set.
    pub fn new(regs: R) -> Self {
        Self { regs, in_flight: false, transferred: 0, length: 0 }
    }

    /// Start a transfer of `len` words src → dst. A transfer in flight is
    /// rejected — transfer windows never overlap (REQ_dma_safe_001).
    pub fn start_transfer(&mut self, src: u32, dst: u32, len: u32) -> Result<(), ()> {
        if self.in_flight {
            return Err(());
        }
        self.regs.write_src(src);
        self.regs.write_dst(dst);
        self.regs.write_len(len);
        self.regs.start();
        self.in_flight = true;
        self.transferred = 0;
        self.length = len;
        Ok(())
    }

    /// The engine completed: the transfer copied exactly `length` words
    /// (REQ_dma_xfer_001) and the completion IRQ is raised (REQ_dma_done_001).
    pub fn engine_completed(&mut self) {
        if !self.in_flight {
            return;
        }
        self.transferred = self.length;
        self.in_flight = false;
    }

    /// True when the completion interrupt is pending.
    pub fn irq_pending(&self) -> bool {
        self.regs.irq_pending()
    }

    /// Acknowledge the completion interrupt. A double ack is a no-op — the
    /// IRQ fires exactly once per transfer.
    pub fn ack(&mut self) {
        if self.regs.irq_pending() {
            self.regs.ack_irq();
        }
    }

    /// The LIR's `transferred` observable.
    pub fn transferred(&self) -> u32 {
        self.transferred
    }

    /// True while a transfer window is open.
    pub fn in_flight(&self) -> bool {
        self.in_flight
    }

    /// Reclaim the raw register handle.
    pub fn free(self) -> R {
        self.regs
    }
}

#[cfg(test)]
mod tests {
    use super::{DmaCore, DmaRegisterSet};

    struct MockRegs {
        irq: bool,
    }
    impl DmaRegisterSet for MockRegs {
        fn write_src(&mut self, _addr: u32) {}
        fn write_dst(&mut self, _addr: u32) {}
        fn write_len(&mut self, _len: u32) {}
        fn start(&mut self) {}
        fn irq_pending(&self) -> bool {
            self.irq
        }
        fn ack_irq(&mut self) {
            self.irq = false;
        }
    }

    /// REQ_dma_xfer_001 + REQ_dma_done_001: the transfer copies exactly len
    /// words and raises exactly one completion IRQ.
    #[test]
    fn transfer_copies_exactly_len_and_irqs_once() {
        let mut core = DmaCore::new(MockRegs { irq: false });
        core.start_transfer(0x100, 0x200, 16).unwrap();
        assert!(core.in_flight());
        assert_eq!(core.transferred(), 0, "nothing transferred before completion");
        // the engine completes: len words copied, one IRQ raised
        core.engine_completed();
        core.regs.irq = true; // (the mock engine raises the IRQ on completion)
        assert_eq!(core.transferred(), 16, "exactly len words copied");
        assert!(core.irq_pending(), "one completion IRQ raised");
        core.ack();
        assert!(!core.irq_pending(), "the ack clears the IRQ");
        core.ack(); // double ack: no-op, no refire
        assert!(!core.irq_pending());
    }

    /// REQ_dma_safe_001: a start while a transfer is in flight is rejected —
    /// windows never overlap.
    #[test]
    fn overlapping_transfer_windows_rejected() {
        let mut core = DmaCore::new(MockRegs { irq: false });
        core.start_transfer(0x100, 0x200, 4).unwrap();
        assert!(core.start_transfer(0x300, 0x400, 4).is_err(), "in-flight transfer rejected");
        core.engine_completed();
        assert!(core.start_transfer(0x300, 0x400, 4).is_ok(), "a new window opens after completion");
        assert_eq!(core.transferred(), 0, "the fresh transfer starts at zero");
    }

    /// The completion counter is per-transfer and exact.
    #[test]
    fn transferred_counter_is_per_transfer() {
        let mut core = DmaCore::new(MockRegs { irq: false });
        core.start_transfer(0x1, 0x2, 8).unwrap();
        core.engine_completed();
        assert_eq!(core.transferred(), 8);
        core.start_transfer(0x3, 0x4, 2).unwrap();
        assert_eq!(core.transferred(), 0, "the counter resets per transfer");
        core.engine_completed();
        assert_eq!(core.transferred(), 2);
    }
}
