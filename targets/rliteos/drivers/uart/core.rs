//! ISA-agnostic UART driver core (`REQ_uart_core_001`, `REQ_uart_16550_dual_001`).
//!
//! The register/state-machine logic is written once and parameterized over the
//! [`UartRegisterSet`] access primitives; per-ISA bindings
//! ([`crate::bindings::mmio`] and [`crate::bindings::x86_portio`] style) supply
//! the flags/data access. No `#[cfg(target_arch)]`, no raw pointer arithmetic
//! here (`REQ_conv_isa_free_001`).

/// The register access surface a binding must provide (flag test + data move).
pub trait UartRegisterSet {
    /// True when the transmit FIFO accepts another octet (TXFE / THRE).
    fn tx_ready(&self) -> bool;

    /// True when the receive FIFO holds an octet (RXFE / DR).
    fn rx_ready(&self) -> bool;

    /// Write one octet to the data register (DR / THR).
    fn write_data(&mut self, value: u8);

    /// Read one octet from the data register (DR / RBR).
    fn read_data(&mut self) -> u8;
}

/// The portable UART state machine: blocking TX/RX with FIFO gating
/// (`REQ_uart_tx_001`, `REQ_uart_rx_001`), flush-to-empty (`REQ_uart_tx_002`).
pub struct UartCore<R: UartRegisterSet> {
    regs: R,
    /// Transmitted octet count (`tx_count`).
    pub tx_count: usize,
    /// Received octet count (`rx_count`).
    pub rx_count: usize,
    /// Occupied TX FIFO slots since the last flush (`fifo_used`).
    pub fifo_used: usize,
}

impl<R: UartRegisterSet> UartCore<R> {
    /// Bind the core to a register set.
    pub const fn new(regs: R) -> Self {
        Self { regs, tx_count: 0, rx_count: 0, fifo_used: 0 }
    }

    /// Reclaim the raw register handle (wrapper contract, `REQ_hal_wrapper_001`).
    pub fn free(self) -> R {
        self.regs
    }

    /// Blocking transmit of one octet: wait until TXFE, then write.
    pub fn write_byte(&mut self, value: u8) {
        while !self.regs.tx_ready() {} // REQ_uart_tx_001
        self.regs.write_data(value);
        self.tx_count += 1;
        self.fifo_used += 1;
    }

    /// Blocking receive of one octet: wait until RXFE, then read.
    pub fn read_byte(&mut self) -> u8 {
        while !self.regs.rx_ready() {} // REQ_uart_rx_001
        let b = self.regs.read_data();
        self.rx_count += 1;
        b
    }

    /// Drain the transmit FIFO (`REQ_uart_tx_002`).
    pub fn flush(&mut self) {
        while !self.regs.tx_ready() {}
        self.fifo_used = 0;
    }
}
