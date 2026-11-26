//! Host-side mock implementations — one per trait (HAL.md Phase 1 deliverable,
//! `REQ_hal_mocks_001`). They encode the requirement-level state transitions so
//! the crate's tests can discharge the `requirements/hal.yaml` postconditions.

use crate::blocking::ConsoleBlocking;
use crate::console::Console;
use crate::error::{HalError, HalResult};
use crate::interrupt::{InterruptController, Irq};
use crate::io::{MmioOp, PortIoOp};
use crate::mmu::{DeviceRegion, Mmu};
use crate::timer::{Deadline, Monotonic};

/// Mock console with a fixed-capacity transmit FIFO model.
pub struct MockConsole {
    /// Accepted-but-unflushed octet count (the transmit FIFO).
    pub fifo_used: usize,
    /// Total accepted octet count (`tx_count` in `REQ_hal_console_001`).
    pub tx_count: usize,
    capacity: usize,
    initialized: bool,
}

impl MockConsole {
    /// Create a mock console with the given FIFO capacity.
    pub fn new(capacity: usize) -> Self {
        Self { fifo_used: 0, tx_count: 0, capacity, initialized: false }
    }
}

impl Console for MockConsole {
    fn init(&mut self) -> HalResult<()> {
        self.initialized = true;
        Ok(())
    }

    fn tx_ready(&self) -> bool {
        self.initialized && self.fifo_used < self.capacity
    }

    fn rx_ready(&self) -> bool {
        self.initialized
    }
}

impl ConsoleBlocking for MockConsole {
    fn write_str(&mut self, s: &str) -> HalResult<usize> {
        let n = s.len();
        self.fifo_used += n;
        self.tx_count += n;
        Ok(n)
    }

    fn flush(&mut self) -> HalResult<()> {
        self.fifo_used = 0;
        Ok(())
    }
}

/// Mock interrupt controller: 32 sources as bitmasks.
pub struct MockIntc {
    enabled_mask: u32,
    pending_mask: u32,
    masked: bool,
    priority: [u8; 32],
}

impl MockIntc {
    /// Create a controller with all sources disabled and unmasked.
    pub fn new() -> Self {
        Self { enabled_mask: 0, pending_mask: 0, masked: false, priority: [0; 32] }
    }

    /// Simulate a device raising an interrupt.
    pub fn raise(&mut self, irq: Irq) {
        if irq.number() < 32 {
            self.pending_mask |= 1 << irq.number();
        }
    }

    /// True when the source is enabled.
    pub fn enabled(&self, irq: Irq) -> bool {
        self.enabled_mask & (1 << irq.number()) != 0
    }

    /// True when the source is pending.
    pub fn pending(&self, irq: Irq) -> bool {
        self.pending_mask & (1 << irq.number()) != 0
    }

    /// True while all interrupts are masked.
    pub fn masked(&self) -> bool {
        self.masked
    }
}

impl InterruptController for MockIntc {
    fn enable(&mut self, irq: Irq) -> HalResult<()> {
        if irq.number() >= 32 {
            return Err(HalError::InvalidArg);
        }
        self.enabled_mask |= 1 << irq.number();
        Ok(())
    }

    fn disable(&mut self, irq: Irq) -> HalResult<()> {
        if irq.number() >= 32 {
            return Err(HalError::InvalidArg);
        }
        self.enabled_mask &= !(1 << irq.number());
        Ok(())
    }

    fn set_priority(&mut self, irq: Irq, priority: u8) -> HalResult<()> {
        if irq.number() >= 32 {
            return Err(HalError::InvalidArg);
        }
        self.priority[irq.number() as usize] = priority;
        Ok(())
    }

    fn claim(&mut self) -> Option<Irq> {
        if self.masked {
            return None;
        }
        let dispatchable = self.pending_mask & self.enabled_mask;
        for n in 0..32 {
            if dispatchable & (1 << n) != 0 {
                self.pending_mask &= !(1 << n);
                return Some(Irq::new(n));
            }
        }
        None
    }

    fn complete(&mut self, irq: Irq) {
        self.pending_mask &= !(1 << irq.number());
    }

    fn mask_all(&mut self) {
        self.masked = true;
    }

    fn unmask_all(&mut self) {
        self.masked = false;
    }
}

/// Mock monotonic timer.
pub struct MockTimer {
    ticks: u64,
    /// The armed one-shot deadline, if any.
    pub deadline: Option<u64>,
}

impl MockTimer {
    /// Create a timer at tick zero.
    pub fn new() -> Self {
        Self { ticks: 0, deadline: None }
    }

    /// Advance the clock by one tick.
    pub fn tick(&mut self) {
        self.ticks += 1;
    }
}

impl Monotonic for MockTimer {
    fn now(&self) -> u64 {
        self.ticks
    }
}

impl Deadline for MockTimer {
    fn set_deadline(&mut self, deadline: u64) -> HalResult<()> {
        if deadline <= self.ticks {
            return Err(HalError::InvalidArg); // REQ_hal_timer_002: t > now
        }
        self.deadline = Some(deadline);
        Ok(())
    }
}

/// Mock MMU: a fixed set of mappable device regions.
pub struct MockMmu {
    mapped: [Option<DeviceRegion>; 8],
}

impl MockMmu {
    /// Create an MMU with nothing mapped.
    pub fn new() -> Self {
        Self { mapped: [None; 8] }
    }
}

impl Mmu for MockMmu {
    fn map_device(&mut self, region: DeviceRegion) -> HalResult<()> {
        if region.base % 0x1000 != 0 {
            return Err(HalError::InvalidArg); // page-aligned precondition
        }
        for slot in self.mapped.iter_mut() {
            if slot.is_none() {
                *slot = Some(region);
                return Ok(());
            }
        }
        Err(HalError::Unavailable)
    }

    fn unmap_device(&mut self, region: DeviceRegion) -> HalResult<()> {
        for slot in self.mapped.iter_mut() {
            if *slot == Some(region) {
                *slot = None;
            }
        }
        Ok(())
    }

    fn is_mapped(&self, region: DeviceRegion) -> bool {
        self.mapped.contains(&Some(region))
    }
}

/// Mock MMIO region: a small register file.
pub struct MockMmio {
    regs: [u32; 16],
}

impl MockMmio {
    /// Create a zeroed register file.
    pub fn new() -> Self {
        Self { regs: [0; 16] }
    }
}

impl MmioOp for MockMmio {
    fn read32(&self, offset: u32) -> u32 {
        self.regs.get(offset as usize).copied().unwrap_or(0)
    }

    fn write32(&mut self, offset: u32, value: u32) {
        if let Some(slot) = self.regs.get_mut(offset as usize) {
            *slot = value;
        }
    }
}

/// Mock port-I/O region for x86 bindings.
pub struct MockPortIo {
    ports: [u8; 256],
}

impl MockPortIo {
    /// Create a zeroed port space.
    pub fn new() -> Self {
        Self { ports: [0; 256] }
    }
}

impl PortIoOp for MockPortIo {
    fn inb(&self, port: u16) -> u8 {
        self.ports[port as usize]
    }

    fn outb(&mut self, port: u16, value: u8) {
        self.ports[port as usize] = value;
    }
}

/// Wrapper-contract example (`REQ_hal_wrapper_001`/`002`): a non-`Copy` device
/// wrapper owning a [`MockMmio`] region. `free` consumes the wrapper and returns
/// the raw handle; the register-access type is re-exported under the name `pac`.
pub struct MockUart {
    regs: MockMmio,
}

impl MockUart {
    /// Bind the wrapper to a mock MMIO region.
    pub fn new(regs: MockMmio) -> Self {
        Self { regs }
    }

    /// Reclaim the raw resource handle on teardown (`REQ_hal_wrapper_001`).
    pub fn free(self) -> MockMmio {
        self.regs
    }
}

/// Register-access crate re-export (`REQ_hal_wrapper_002`): upper layers may
/// use `MockUart::pac` as the stable escape hatch for device-specific
/// operations.
pub mod pac {
    //! Re-export of the register-access type backing [`super::MockUart`].
    pub use super::MockMmio;
}
