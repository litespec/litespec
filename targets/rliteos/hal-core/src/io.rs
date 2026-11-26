//! Resource-access traits (`REQ_hal_resources_001`): driver-facing access
//! primitives, deliberately separate from the platform-wide HAL services.
//! The trait surface is safe; per-arch implementations perform the volatile
//! device access (the `unsafe` lives in `hal-arch-*`, never in `hal-core`).

use crate::interrupt::Irq;

/// Volatile 32-bit reads/writes over a mapped device region.
pub trait MmioOp {
    /// Read a 32-bit register at `offset` from the mapped region base.
    fn read32(&self, offset: u32) -> u32;

    /// Write a 32-bit register at `offset`.
    fn write32(&mut self, offset: u32, value: u32);
}

/// x86 port-mapped I/O (`in`/`out`).
pub trait PortIoOp {
    /// Read a byte from a port.
    fn inb(&self, port: u16) -> u8;

    /// Write a byte to a port.
    fn outb(&mut self, port: u16, value: u8);
}

/// Minimal IRQ masking/acknowledgement for drivers, layered on the
/// interrupt-controller HAL.
pub trait IrqOp {
    /// Mask a single source.
    fn mask(&mut self, irq: Irq);

    /// Unmask a single source.
    fn unmask(&mut self, irq: Irq);

    /// Acknowledge a delivered interrupt.
    fn ack(&mut self, irq: Irq);
}
