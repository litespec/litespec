//! Timer subsystem (`REQ_hal_timer_001`/`002`): monotonic time and one-shot
//! deadlines. Implementations: ARM generic timer, TSC/HPET (x86), CLINT
//! (riscv) — the traits hide the source.

use crate::error::HalResult;

/// A monotonic clock: `now` never decreases (`REQ_hal_timer_001`).
pub trait Monotonic {
    /// The current time in platform ticks.
    fn now(&self) -> u64;
}

/// One-shot deadline arming (`REQ_hal_timer_002`).
pub trait Deadline {
    /// Arm a one-shot deadline; requires `deadline > now` (`HalError::InvalidArg`
    /// otherwise). The interrupt fires once at the deadline.
    fn set_deadline(&mut self, deadline: u64) -> HalResult<()>;
}
