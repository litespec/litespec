//! MMIO binding for the UART core (PL011 register layout: FR at byte 0x18,
//! DR at byte 0x00; word-addressable via `hal_core::MmioOp`).
//!
//! Same register state machine as the port-mapped 16550 binding — the
//! cross-ISA same-logic pair of `REQ_uart_16550_dual_001`.

use hal_core::io::MmioOp;

use crate::core::UartRegisterSet;

const FR_WORD: u32 = 0x18 / 4; // byte 0x18 = word index 6
const DR_WORD: u32 = 0x00 / 4;
const FR_TXFE: u32 = 1 << 7;
const FR_RXFE: u32 = 1 << 4;

/// PL011-layout register access over any `MmioOp` handle.
pub struct MmioUart<M: MmioOp> {
    regs: M,
}

impl<M: MmioOp> MmioUart<M> {
    /// Bind the register set to an MMIO region.
    pub const fn new(regs: M) -> Self {
        Self { regs }
    }

    /// Reclaim the MMIO handle.
    pub fn free(self) -> M {
        self.regs
    }
}

impl<M: MmioOp> UartRegisterSet for MmioUart<M> {
    fn tx_ready(&self) -> bool {
        self.regs.read32(FR_WORD) & FR_TXFE != 0
    }

    fn rx_ready(&self) -> bool {
        self.regs.read32(FR_WORD) & FR_RXFE != 0
    }

    fn write_data(&mut self, value: u8) {
        self.regs.write32(DR_WORD, value as u32);
    }

    fn read_data(&mut self) -> u8 {
        self.regs.read32(DR_WORD) as u8
    }
}
