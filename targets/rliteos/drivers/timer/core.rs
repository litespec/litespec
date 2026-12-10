//! ISA-agnostic timer driver core (``/`002`, ``,
//! ``): the periodic countdown state machine, written once
//! and parameterized over [`TimerDevice`]. No `#[cfg(target_arch)]`, no raw
//! pointer arithmetic here.

use hal_core::error::{HalError, HalResult};

/// The register access surface a binding must provide.
pub trait TimerDevice {
 /// Arm the hardware compare/deadline register (one-shot interrupt source).
 fn set_compare(&mut self, ticks: u64);

 /// Acknowledge the timer interrupt (`mmio_write(IRQ_ACK, 1)` in the LIR).
 fn ack_irq(&mut self);
}

/// The portable timer state machine: periodic arm, cancel, ISR tick handling.
pub struct TimerCore<D: TimerDevice> {
 dev: D,
 /// Remaining ticks until the next interrupt (`ticks` in the LIR).
 pub ticks: u64,
 /// The armed period; reloaded after each interrupt.
 pub period: u64,
}

impl<D: TimerDevice> TimerCore<D> {
 /// Bind the core to a timer device.
 pub const fn new(dev: D) -> Self {
 Self { dev, ticks: 0, period: 0 }
 }

 /// Reclaim the raw device handle (wrapper contract, ``).
 pub fn free(self) -> D {
 self.dev
 }

 /// Arm a periodic timer: `ticks' = period`.
 pub fn set_periodic(&mut self, period: u64) -> HalResult<()> {
 if period == 0 {
 return Err(HalError::InvalidArg); // Pre: period > 0
 }
 self.period = period;
 self.ticks = period;
 self.dev.set_compare(period);
 Ok(())
 }

 /// Disarm the timer: `ticks' = 0` without an interrupt.
 pub fn cancel(&mut self) {
 self.ticks = 0;
 }

 /// ISR tick handler: decrement; at zero,
 /// acknowledge and reload the period. Invariant `ticks >= 0` holds.
 pub fn handle_tick(&mut self) {
 if self.ticks > 0 {
 if self.ticks == 1 {
 self.dev.ack_irq();
 self.ticks = self.period;
 self.dev.set_compare(self.period);
 } else {
 self.ticks -= 1;
 }
 }
 }
}
