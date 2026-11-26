//! `hal-core` — ISA-agnostic hardware abstraction traits for rliteos.
//!
//! Crate-level safety contract (HAL.md Phase 1, requirement
//! `REQ_hal_crate_safety_001`): this crate contains **no `unsafe` code by
//! construction** and every public item is documented. All fallible operations
//! return [`HalResult`]; trait methods accept borrowed slices where possible to
//! preserve zero-copy semantics.
//!
//! Subsystems (`REQ_hal_console_001` … `REQ_hal_mmu_001`): [`Console`] /
//! [`blocking::ConsoleBlocking`], [`InterruptController`] with the RAII
//! [`InterruptMask`] guard, [`Monotonic`]/[`Deadline`] timers, and [`Mmu`].
//! Resource-access traits (`REQ_hal_resources_001`): [`MmioOp`], [`PortIoOp`],
//! [`IrqOp`] — deliberately separate from the platform-wide HAL services.
//!
//! Execution-model separation (`REQ_hal_exec_model_001`): inherent traits hold
//! init/status only; blocking operations live under [`blocking`].

#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod blocking;
pub mod console;
pub mod error;
pub mod interrupt;
pub mod io;
pub mod mmu;
pub mod timer;

#[cfg(test)]
pub mod mock;

pub use console::Console;
pub use error::{HalError, HalResult};
pub use interrupt::{InterruptController, InterruptMask, Irq};
pub use io::{IrqOp, MmioOp, PortIoOp};
pub use mmu::{DeviceRegion, Mmu};
pub use timer::{Deadline, Monotonic};

/// The resource-handle reclamation contract (`REQ_hal_wrapper_001`).
///
/// Non-`Copy` wrapper types that own device resources (mapped MMIO regions,
/// port ranges, IRQ handles) must provide a `free` method that consumes the
/// wrapper, resets the peripheral if necessary, and returns the raw resource
/// handles it was created from, so the driver domain can reclaim them on
/// teardown. Wrappers also re-export their register-access crate under the name
/// `pac` (`REQ_hal_wrapper_002`).
///
/// This is a documented convention rather than a trait: Rust cannot enforce
/// "a type has a consuming `free` method" without negative impls. The
/// convention is exercised by the mocks in [`mock`] and enforced by review and
/// the driver-domain lifecycle requirements.
pub mod wrapper_contract {
    //! Wrapper interoperability contract documentation (see [`crate`]).
}

/// Core tests exercised by the host-side mock implementations.
///
/// These encode the requirement-level checks of `requirements/hal.yaml`:
/// console write/flush bookkeeping, interrupt enable/claim/complete semantics,
/// masking-guard restoration, and timer monotonicity.
#[cfg(test)]
mod tests {
    use super::blocking::ConsoleBlocking;
    use super::mock::{MockConsole, MockIntc, MockTimer};
    use super::{Console, Deadline, HalResult, InterruptController, InterruptMask, Irq, Monotonic};

    /// `REQ_hal_console_001`/`002`: `write_str` accepts every byte and `flush`
    /// completes only when the transmit FIFO is empty.
    #[test]
    fn console_write_and_flush_bookkeeping() -> HalResult<()> {
        let mut c = MockConsole::new(16);
        c.init()?;
        let n = c.write_str("hello")?;
        assert_eq!(n, 5);
        assert_eq!(c.tx_count, 5);
        assert_eq!(c.fifo_used, 5);
        c.flush()?;
        assert_eq!(c.fifo_used, 0, "flush must empty the transmit FIFO");
        Ok(())
    }

    /// `REQ_hal_intc_001`: only enabled sources are dispatched; claim/complete
    /// moves a pending source through the lifecycle.
    #[test]
    fn interrupt_lifecycle() {
        let mut intc = MockIntc::new();
        intc.enable(Irq::new(3)).unwrap();
        assert!(!intc.enabled(Irq::new(4)));
        intc.raise(Irq::new(4)); // disabled: never dispatched
        assert_eq!(intc.claim(), None);
        intc.raise(Irq::new(3));
        assert_eq!(intc.claim(), Some(Irq::new(3)));
        intc.complete(Irq::new(3));
        assert!(!intc.pending(Irq::new(3)));
    }

    /// `REQ_hal_intc_guard_001`: the RAII guard restores interrupts on drop.
    #[test]
    fn masking_guard_restores_on_drop() {
        let mut intc = MockIntc::new();
        intc.enable(Irq::new(1)).unwrap();
        intc.raise(Irq::new(1));
        assert_eq!(intc.claim(), Some(Irq::new(1)), "delivery works before masking");
        intc.raise(Irq::new(1));
        {
            let _guard = InterruptMask::new(&mut intc); // holds &mut for the region
        }
        assert!(!intc.masked(), "interrupts must be re-enabled when the guard drops");
        assert_eq!(intc.claim(), Some(Irq::new(1)), "delivery resumed after the guard dropped");
    }

    /// `REQ_hal_timer_001`: `now` is monotonic.
    #[test]
    fn timer_now_is_monotonic() {
        let mut t = MockTimer::new();
        let a = t.now();
        t.tick();
        let b = t.now();
        assert!(b >= a);
    }

    /// `REQ_hal_timer_002`: `set_deadline` arms a one-shot deadline.
    #[test]
    fn timer_deadline_arms() {
        let mut t = MockTimer::new();
        t.tick();
        t.tick();
        t.set_deadline(t.now() + 10).unwrap();
        assert_eq!(t.deadline, Some(t.now() + 10));
    }
}
