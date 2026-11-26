//! RISC-V SiFive-style UART binding (`REQ_uart_tx_001`/`002`, `REQ_uart_rx_001`).
//!
//! SiFive UART: `txdata` at +0x00 (bit 31 = TX full), `rxdata` at +0x04
//! (bit 31 = RX empty). MMIO base 0x1001_3000 for the QEMU `virt` board.
//! Volatile access (`unsafe`) is confined to this crate.

use hal_core::blocking::ConsoleBlocking;
use hal_core::console::Console;
use hal_core::error::HalResult;

const UART0_BASE: usize = 0x1001_3000;
const TXDATA: usize = 0x00;
const RXDATA: usize = 0x04;
const TX_FULL: u32 = 1 << 31;
const RX_EMPTY: u32 = 1 << 31;

/// SiFive UART at the QEMU `virt` default base address.
pub struct SifiveUart {
    /// Transmitted octet count.
    pub tx_count: usize,
    /// Received octet count.
    pub rx_count: usize,
}

impl SifiveUart {
    /// Create the SiFive binding.
    pub const fn new() -> Self {
        Self { tx_count: 0, rx_count: 0 }
    }

    #[inline]
    fn read_txdata(&self) -> u32 {
        unsafe { core::ptr::read_volatile((UART0_BASE + TXDATA) as *const u32) }
    }

    #[inline]
    fn read_rxdata(&self) -> u32 {
        unsafe { core::ptr::read_volatile((UART0_BASE + RXDATA) as *const u32) }
    }

    #[inline]
    fn write_txdata(&mut self, value: u8) {
        unsafe { core::ptr::write_volatile((UART0_BASE + TXDATA) as *mut u32, value as u32) }
    }

    /// Blocking receive of one octet (`REQ_uart_rx_001`).
    pub fn read_byte(&mut self) -> HalResult<u8> {
        while !self.rx_ready() {}
        let b = self.read_rxdata() as u8;
        self.rx_count += 1;
        Ok(b)
    }
}

impl Console for SifiveUart {
    fn init(&mut self) -> HalResult<()> {
        Ok(())
    }

    fn tx_ready(&self) -> bool {
        self.read_txdata() & TX_FULL == 0
    }

    fn rx_ready(&self) -> bool {
        self.read_rxdata() & RX_EMPTY == 0
    }
}

impl ConsoleBlocking for SifiveUart {
    fn write_str(&mut self, s: &str) -> HalResult<usize> {
        for b in s.bytes() {
            while !self.tx_ready() {}
            self.write_txdata(b);
            self.tx_count += 1;
        }
        Ok(s.len())
    }

    fn flush(&mut self) -> HalResult<()> {
        while !self.tx_ready() {}
        Ok(())
    }
}
