//! Port-mapped 16550 binding for the UART core (COM1 0x3F8, LSR at +5).
//!
//! The same register state machine as the MMIO binding, over
//! `hal_core::PortIoOp` — the x86 leg of `REQ_uart_16550_dual_001`.

use hal_core::io::PortIoOp;

use crate::core::UartRegisterSet;

const COM1_BASE: u16 = 0x3F8;
const THR_RBR: u16 = COM1_BASE;
const LSR: u16 = COM1_BASE + 5;
const LSR_THRE: u8 = 1 << 5;
const LSR_DR: u8 = 1 << 0;

/// 16550 register access over any `PortIoOp` handle.
pub struct PortIoUart<P: PortIoOp> {
    ports: P,
}

impl<P: PortIoOp> PortIoUart<P> {
    /// Bind the register set to a port-I/O provider.
    pub const fn new(ports: P) -> Self {
        Self { ports }
    }

    /// Reclaim the port handle.
    pub fn free(self) -> P {
        self.ports
    }
}

impl<P: PortIoOp> UartRegisterSet for PortIoUart<P> {
    fn tx_ready(&self) -> bool {
        self.ports.inb(LSR) & LSR_THRE != 0
    }

    fn rx_ready(&self) -> bool {
        self.ports.inb(LSR) & LSR_DR != 0
    }

    fn write_data(&mut self, value: u8) {
        self.ports.outb(THR_RBR, value);
    }

    fn read_data(&mut self) -> u8 {
        self.ports.inb(THR_RBR)
    }
}
