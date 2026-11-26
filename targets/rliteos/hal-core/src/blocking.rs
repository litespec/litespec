//! Blocking execution model (`REQ_hal_exec_model_001`): synchronous read/write
//! traits kept separate from the inherent traits, mirroring `embedded-hal` 1.0.

use crate::console::Console;
use crate::error::HalResult;

/// Blocking console I/O: the caller waits for the device.
pub trait ConsoleBlocking: Console {
    /// Write the whole string, blocking until every byte is accepted.
    /// Returns the number of bytes written (all of them on success).
    fn write_str(&mut self, s: &str) -> HalResult<usize>;

    /// Block until the transmit FIFO is empty (`REQ_hal_console_002`).
    fn flush(&mut self) -> HalResult<()>;
}
