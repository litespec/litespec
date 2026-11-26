//! Console subsystem (`REQ_hal_console_001`/`002`): early-boot logging without
//! a full driver stack. Inherent operations (init/status) only; blocking I/O
//! lives in [`crate::blocking`] per the execution-model separation.

use crate::error::HalResult;

/// Inherent console operations: initialization and status query.
pub trait Console {
    /// Initialize the console; idempotent on a HAL mock and on hardware.
    fn init(&mut self) -> HalResult<()>;

    /// True when the transmit FIFO can accept at least one more octet.
    fn tx_ready(&self) -> bool;

    /// True when the receive FIFO holds at least one octet.
    fn rx_ready(&self) -> bool;
}
