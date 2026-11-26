//! ISA-agnostic interrupt-controller driver core (`REQ_intc_enable_001`,
//! `REQ_intc_disable_001`, `REQ_intc_ack_001`, `REQ_intc_route_001`): the
//! enable/pending set state machine (SetUpdate semantics from the LIR),
//! parameterized over [`IntcDevice`]. No `#[cfg(target_arch)]`, no raw pointer
//! arithmetic here (`REQ_conv_isa_free_001`).

use hal_core::error::{HalError, HalResult};

/// The register access surface a binding must provide (max 64 sources).
pub trait IntcDevice {
    /// Enable a source line at the controller.
    fn enable_line(&mut self, irq: u32);

    /// Disable a source line at the controller.
    fn disable_line(&mut self, irq: u32);

    /// Acknowledge (EOI) a delivered source.
    fn ack(&mut self, irq: u32);

    /// The controller's pending mask (raised by devices).
    fn pending_mask(&self) -> u64;
}

/// The portable controller state machine over `enabled`/`pending` sets.
pub struct IntcCore<D: IntcDevice> {
    dev: D,
    max_irq: u32,
    /// Enabled sources bitmask (`enabled` in the LIR).
    pub enabled: u64,
}

impl<D: IntcDevice> IntcCore<D> {
    /// Bind the core to a controller device.
    pub const fn new(dev: D, max_irq: u32) -> Self {
        Self { dev, max_irq, enabled: 0 }
    }

    /// Reclaim the raw device handle (wrapper contract, `REQ_hal_wrapper_001`).
    pub fn free(self) -> D {
        self.dev
    }

    /// Enable a source (`REQ_intc_enable_001`): idempotent add to `enabled`.
    pub fn enable(&mut self, irq: u32) -> HalResult<()> {
        if irq >= self.max_irq {
            return Err(HalError::InvalidArg); // Pre: irq in 0..255
        }
        self.enabled |= 1 << irq;
        self.dev.enable_line(irq);
        Ok(())
    }

    /// Disable a source (`REQ_intc_disable_001`): remove from `enabled`.
    pub fn disable(&mut self, irq: u32) -> HalResult<()> {
        if irq >= self.max_irq {
            return Err(HalError::InvalidArg);
        }
        self.enabled &= !(1 << irq);
        self.dev.disable_line(irq);
        Ok(())
    }

    /// Acknowledge a delivered source (`REQ_intc_ack_001`, `Ctx: isr`):
    /// clears the pending bit and raises the EOI.
    pub fn ack(&mut self, irq: u32) {
        self.dev.ack(irq);
    }

    /// Claim the lowest dispatched source (`REQ_intc_route_001`): only sources
    /// in `pending ∩ enabled` are dispatched.
    pub fn claim(&mut self) -> Option<u32> {
        let dispatch = self.dev.pending_mask() & self.enabled;
        if dispatch == 0 {
            None
        } else {
            Some(dispatch.trailing_zeros())
        }
    }
}
