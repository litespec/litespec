//! MMIO interrupt-controller binding (GIC-style: enable word 0, EOI word 1,
//! pending read word 2).

use hal_core::io::MmioOp;

use crate::core::IntcDevice;

const ENABLE_WORD: u32 = 0;
const EOI_WORD: u32 = 1;
const PENDING_WORD: u32 = 2;

/// Controller register access over any `MmioOp` handle.
pub struct MmioIntc<M: MmioOp> {
    regs: M,
}

impl<M: MmioOp> MmioIntc<M> {
    /// Bind the device to an MMIO region.
    pub const fn new(regs: M) -> Self {
        Self { regs }
    }

    /// Reclaim the MMIO handle.
    pub fn free(self) -> M {
        self.regs
    }
}

impl<M: MmioOp> IntcDevice for MmioIntc<M> {
    fn enable_line(&mut self, irq: u32) {
        self.regs.write32(ENABLE_WORD, 1 << irq);
    }

    fn disable_line(&mut self, irq: u32) {
        self.regs.write32(ENABLE_WORD, !(1 << irq));
    }

    fn ack(&mut self, _irq: u32) {
        self.regs.write32(EOI_WORD, 1);
    }

    fn pending_mask(&self) -> u64 {
        self.regs.read32(PENDING_WORD) as u64
    }
}
