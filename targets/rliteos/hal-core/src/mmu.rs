//! MMU subsystem (`REQ_hal_mmu_001`): mapping of device physical ranges. MMIO
//! regions must be mapped before any resource access is valid.

use crate::error::HalResult;

/// A device physical region (page-aligned by precondition).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceRegion {
    /// Region base address.
    pub base: usize,
    /// Region length in bytes.
    pub len: usize,
}

impl DeviceRegion {
    /// Construct a device region.
    pub const fn new(base: usize, len: usize) -> Self {
        Self { base, len }
    }
}

/// Device-range mapping. The `accessed implies mapped` invariant
/// (`REQ_hal_mmu_001`) is enforced by implementations refusing unmapped access.
pub trait Mmu {
    /// Map a device region; `HalError::InvalidArg` if it is not page-aligned.
    fn map_device(&mut self, region: DeviceRegion) -> HalResult<()>;

    /// Unmap a device region; idempotent.
    fn unmap_device(&mut self, region: DeviceRegion) -> HalResult<()>;

    /// True when the region is currently mapped.
    fn is_mapped(&self, region: DeviceRegion) -> bool;
}
