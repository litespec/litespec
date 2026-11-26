//! x86 16550 UART binding (`REQ_uart_16550_dual_001`, `REQ_uart_tx_001`).
//!
//! 16550: COM1 base 0x3F8, THR/RBR at +0x00, LSR at +0x05 (THRE bit 5, DR bit 0).
//! The core is parameterized over `hal_core::PortIoOp` — the same register
//! state machine as the MMIO bindings, exercised port-mapped on x86. The raw
//! `in`/`out` instructions live in the port provider (platform blob), keeping
//! this module compilable and testable on the host.

use hal_core::blocking::ConsoleBlocking;
use hal_core::console::Console;
use hal_core::error::HalResult;
use hal_core::io::PortIoOp;

const COM1_BASE: u16 = 0x3F8;
const THR_RBR: u16 = COM1_BASE;
const LSR: u16 = COM1_BASE + 5;
const LSR_THRE: u8 = 1 << 5;
const LSR_DR: u8 = 1 << 0;

/// 16550 UART over any port-I/O provider (the same logic as the MMIO 16550).
pub struct Uart16550<P: PortIoOp> {
    ports: P,
    /// Transmitted octet count.
    pub tx_count: usize,
    /// Received octet count.
    pub rx_count: usize,
}

impl<P: PortIoOp> Uart16550<P> {
    /// Bind a 16550 to a port-I/O provider.
    pub const fn new(ports: P) -> Self {
        Self { ports, tx_count: 0, rx_count: 0 }
    }

    /// Reclaim the raw port handle (wrapper contract, `REQ_hal_wrapper_001`).
    pub fn free(self) -> P {
        self.ports
    }

    /// Blocking receive of one octet (`REQ_uart_rx_001`).
    pub fn read_byte(&mut self) -> HalResult<u8> {
        while !self.rx_ready() {}
        let b = self.ports.inb(THR_RBR);
        self.rx_count += 1;
        Ok(b)
    }
}

impl<P: PortIoOp> Console for Uart16550<P> {
    fn init(&mut self) -> HalResult<()> {
        Ok(())
    }

    fn tx_ready(&self) -> bool {
        self.ports.inb(LSR) & LSR_THRE != 0
    }

    fn rx_ready(&self) -> bool {
        self.ports.inb(LSR) & LSR_DR != 0
    }
}

impl<P: PortIoOp> ConsoleBlocking for Uart16550<P> {
    fn write_str(&mut self, s: &str) -> HalResult<usize> {
        for b in s.bytes() {
            while !self.tx_ready() {}
            self.ports.outb(THR_RBR, b);
            self.tx_count += 1;
        }
        Ok(s.len())
    }

    fn flush(&mut self) -> HalResult<()> {
        while !self.tx_ready() {}
        Ok(())
    }
}
