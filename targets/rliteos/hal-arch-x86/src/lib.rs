//! `hal-arch-x86` — per-ISA implementations of the `hal-core` traits.
//!
//! Phase 1 skeleton (`REQ_hal_impl_001`): the ISA-specific volatile
//! access (MMIO/port I/O) and interrupt-controller bindings land here; the
//! `unsafe` code of the architecture is confined to this crate, never
//! `hal-core`.

#![no_std]

/// Architecture name marker.
pub const ARCH_NAME: &str = "x86";

/// Per-arch console UART binding (PL011 / SiFive / 16550).
pub mod uart;
