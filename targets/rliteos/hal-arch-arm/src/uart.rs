//! ARM PL011 UART binding (`REQ_uart_tx_001`/`002`, `REQ_uart_rx_001`).
//!
//! QEMU `virt` board: MMIO base 0x0900_0000, DR at +0x00, FR at +0x18, TXFE is
//! FR[7] (tested as `fr >= 128`), RXFE is FR[4] (tested as `fr >= 16`). The
//! volatile access (`unsafe`) is confined to this crate — never `hal-core`.

use hal_core::blocking::ConsoleBlocking;
use hal_core::console::Console;
use hal_core::error::HalResult;

const UART0_BASE: usize = 0x0900_0000;
const UART_DR: usize = 0x00;
const UART_FR: usize = 0x18;
const FR_TXFE: u32 = 1 << 7;
const FR_RXFE: u32 = 1 << 4;

/// PL011 UART at the QEMU `virt` default base address.
pub struct Pl011 {
    /// Transmitted octet count (`tx_count` in REQ_uart_tx_001).
    pub tx_count: usize,
    /// Received octet count (`rx_count` in REQ_uart_rx_001).
    pub rx_count: usize,
}

impl Pl011 {
    /// Create the PL011 binding.
    pub const fn new() -> Self {
        Self { tx_count: 0, rx_count: 0 }
    }

    #[inline]
    fn read_fr(&self) -> u32 {
        unsafe { core::ptr::read_volatile((UART0_BASE + UART_FR) as *const u32) }
    }

    #[inline]
    fn write_dr(&mut self, value: u8) {
        unsafe { core::ptr::write_volatile((UART0_BASE + UART_DR) as *mut u32, value as u32) }
    }

    #[inline]
    fn read_dr(&mut self) -> u8 {
        unsafe { core::ptr::read_volatile((UART0_BASE + UART_DR) as *const u32) as u8 }
    }

    /// Blocking receive of one octet (`REQ_uart_rx_001`).
    pub fn read_byte(&mut self) -> HalResult<u8> {
        while !self.rx_ready() {} // block until RXFE
        let b = self.read_dr();
        self.rx_count += 1;
        Ok(b)
    }
}

impl Console for Pl011 {
    fn init(&mut self) -> HalResult<()> {
        Ok(())
    }

    fn tx_ready(&self) -> bool {
        self.read_fr() & FR_TXFE != 0
    }

    fn rx_ready(&self) -> bool {
        self.read_fr() & FR_RXFE != 0
    }
}

impl ConsoleBlocking for Pl011 {
    fn write_str(&mut self, s: &str) -> HalResult<usize> {
        for b in s.bytes() {
            while !self.tx_ready() {} // REQ_uart_tx_001: block until TXFE
            self.write_dr(b);
            self.tx_count += 1;
        }
        Ok(s.len())
    }

    fn flush(&mut self) -> HalResult<()> {
        while !self.tx_ready() {} // REQ_uart_tx_001/002: FIFO drained
        Ok(())
    }
}
