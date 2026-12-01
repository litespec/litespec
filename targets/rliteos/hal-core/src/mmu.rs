//! MMU subsystem (`REQ_hal_mmu_001`): mapping of device physical ranges. MMIO
//! regions must be mapped before any resource access is valid.

use crate::error::HalResult;

/// The page-level HAL contract (REQ_hal_pagemmu_001, vmm.yaml): per-page
/// map/unmap/remap/translate for the user-VMM activation path. Arch
/// implementations are dormant until the multi-process condition holds; the
/// vmm crate's flat PageTable discharges the semantics host-side today.
pub trait PageMmu {
    /// Map one virtual page to a frame; `InvalidArg` when the address is not
    /// page-aligned.
    fn map_page(&mut self, vaddr: u64, frame: u64) -> HalResult<()>;
    /// Unmap one virtual page.
    fn unmap_page(&mut self, vaddr: u64) -> HalResult<()>;
    /// MOVE — remap dst to src's frame with zero copy (frame identity preserved).
    fn remap_page(&mut self, dst: u64, src: u64) -> HalResult<()>;
    /// Translate a virtual page to its frame; a fault kind when unmapped.
    fn translate_page(&self, vaddr: u64) -> HalResult<Option<u64>>;
}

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
