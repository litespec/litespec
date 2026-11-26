//! MMIO timer binding (CLINT-style: compare register at word 1, ack at word 0).

use hal_core::io::MmioOp;

use crate::core::TimerDevice;

const COMPARE_WORD: u32 = 1;
const ACK_WORD: u32 = 0;

/// Compare/ack register access over any `MmioOp` handle.
pub struct MmioTimer<M: MmioOp> {
    regs: M,
}

impl<M: MmioOp> MmioTimer<M> {
    /// Bind the device to an MMIO region.
    pub const fn new(regs: M) -> Self {
        Self { regs }
    }

    /// Reclaim the MMIO handle.
    pub fn free(self) -> M {
        self.regs
    }
}

impl<M: MmioOp> TimerDevice for MmioTimer<M> {
    fn set_compare(&mut self, ticks: u64) {
        self.regs.write32(COMPARE_WORD, ticks as u32);
    }

    fn ack_irq(&mut self) {
        self.regs.write32(ACK_WORD, 1);
    }
}
