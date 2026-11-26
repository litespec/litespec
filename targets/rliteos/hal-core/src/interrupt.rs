//! Interrupt-controller subsystem (`REQ_hal_intc_001`, `REQ_hal_intc_guard_001`,
//! `REQ_hal_intc_mask_001`): the IRQ lifecycle (enable/disable/set-priority/
//! claim/complete) rather than raw register access, plus the RAII masking guard.

use crate::error::HalResult;

/// An interrupt source number (architecture-independent handle).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Irq(u32);

impl Irq {
    /// Construct an interrupt number.
    pub const fn new(number: u32) -> Self {
        Self(number)
    }

    /// The numeric interrupt number.
    pub const fn number(self) -> u32 {
        self.0
    }
}

/// The interrupt-controller lifecycle. Implementations: GIC (arm), APIC (x86),
/// PLIC (riscv) — the trait exposes the lifecycle, not raw registers.
pub trait InterruptController {
    /// Enable a source; idempotent (`REQ_hal_intc_001`).
    fn enable(&mut self, irq: Irq) -> HalResult<()>;

    /// Disable a source; a disabled source never raises a dispatch.
    fn disable(&mut self, irq: Irq) -> HalResult<()>;

    /// Set the priority of a source.
    fn set_priority(&mut self, irq: Irq, priority: u8) -> HalResult<()>;

    /// Claim the highest-priority pending enabled source, if any.
    fn claim(&mut self) -> Option<Irq>;

    /// Complete (acknowledge) a claimed source, re-enabling delivery.
    fn complete(&mut self, irq: Irq);

    /// Mask all interrupts; the platform must not deliver while masked
    /// (`REQ_hal_intc_mask_001`).
    fn mask_all(&mut self);

    /// Re-enable delivery after masking.
    fn unmask_all(&mut self);
}

/// RAII interrupt-masking guard (`REQ_hal_intc_guard_001`): expresses "these
/// operations must not be interrupted" through the type system. Dropping the
/// guard restores delivery.
pub struct InterruptMask<'a, C: InterruptController> {
    ctrl: &'a mut C,
}

impl<'a, C: InterruptController> InterruptMask<'a, C> {
    /// Mask all interrupts and return the guard.
    pub fn new(ctrl: &'a mut C) -> Self {
        ctrl.mask_all();
        Self { ctrl }
    }
}

impl<C: InterruptController> Drop for InterruptMask<'_, C> {
    fn drop(&mut self) {
        self.ctrl.unmask_all();
    }
}
