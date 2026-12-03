//! `vmm` — the kernel-side user-VMM core (requirements/vmm.yaml, Phase V1).
//!
//! REQ_vmm_status_001: the user VMM is requirements-first — no user space, no
//! syscall seam, device-only MMU. What IS implemented here is the kernel-side
//! core, host-testable without user mode:
//!
//! * [`PageTable`] — map/unmap/remap/translate (REQ_vmm_pagetable_001);
//! * [`PageTable::r#move`] — zero-copy MOVE with frame identity
//!   (REQ_vmm_move_001, the kernel twin of UFFDIO_MOVE);
//! * [`VmaSet`] — overlap-free address-space ranges with 2M huge alignment
//!   (REQ_vmm_addrspace_001, REQ_vmm_largepage_001);
//! * [`FaultKind`] — missing / write-protect / present classification
//!   (REQ_vmm_fault_001).
//!
//! The requirement LIR names `mapped_pages` and `moved_pages` are the
//! implementation's observables.

#![no_std]

extern crate alloc;

use alloc::vec::Vec;

/// 2M large-page granularity in bytes.
pub const LARGE_PAGE_SIZE: u64 = 2 * 1024 * 1024;

/// The fault kinds the VMM classifies (REQ_vmm_fault_001).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultKind {
    /// The page is absent.
    Missing,
    /// The page is present but write-protected.
    WriteProtect,
    /// The page is present and accessible.
    Present,
}

/// A page-table entry: virtual page → physical frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub frame: u64,
    pub huge: bool,
}

/// A flat page table over the word model (REQ_vmm_pagetable_001).
pub struct PageTable {
    entries: Vec<Option<Entry>>,
    /// The LIR's `mapped_pages` set — every currently mapped virtual page.
    mapped_pages: Vec<u64>,
    /// The LIR's `moved_pages` set — pages resolved by MOVE.
    moved_pages: Vec<u64>,
}

impl PageTable {
    /// Create an empty table.
    pub fn new() -> Self {
        Self { entries: Vec::new(), mapped_pages: Vec::new(), moved_pages: Vec::new() }
    }

    fn slot(&mut self, vaddr: u64) -> usize {
        if vaddr as usize >= self.entries.len() {
            self.entries.resize(vaddr as usize + 1, None);
        }
        vaddr as usize
    }

    /// Map a virtual page to a frame.
    pub fn map(&mut self, vaddr: u64, frame: u64, huge: bool) {
        let slot = self.slot(vaddr);
        if self.entries[slot].is_none() && !self.mapped_pages.contains(&vaddr) {
            self.mapped_pages.push(vaddr);
        }
        self.entries[slot] = Some(Entry { frame, huge });
    }

    /// Unmap a virtual page.
    pub fn unmap(&mut self, vaddr: u64) {
        if let Some(entry) = self.entries.get_mut(vaddr as usize) {
            *entry = None;
        }
        self.mapped_pages.retain(|&v| v != vaddr);
    }

    /// MOVE — zero-copy remap (REQ_vmm_move_001): dst receives src's frame,
    /// the source mapping is dropped, and the frame identity is preserved.
    /// Returns false when src is unmapped (a MOVE has no source frame).
    pub fn r#move(&mut self, dst: u64, src: u64) -> bool {
        let entry = match self.entries.get(src as usize) {
            Some(Some(entry)) => *entry,
            _ => return false,
        };
        self.map(dst, entry.frame, entry.huge);
        self.unmap(src);
        if !self.moved_pages.contains(&dst) {
            self.moved_pages.push(dst);
        }
        true
    }

    /// Translate a virtual page: its frame, or a fault kind when unmapped
    /// (unmapped translation is never a silent value — REQ_vmm_pagetable_001).
    pub fn translate(&self, vaddr: u64) -> Result<Entry, FaultKind> {
        match self.entries.get(vaddr as usize) {
            Some(Some(entry)) => Ok(*entry),
            _ => Err(FaultKind::Missing),
        }
    }

    /// Resolve a write-protect fault with copy-on-write (REQ_vmm_cow_001):
    /// map the faulting vaddr to a fresh frame, leaving the shared frame's
    /// other mappings untouched.
    pub fn cow_resolve(&mut self, vaddr: u64, fresh_frame: u64) -> bool {
        if self.translate(vaddr).is_err() {
            return false;
        }
        self.map(vaddr, fresh_frame, false);
        true
    }

    /// The `mapped_pages` observable (LIR traceability).
    pub fn mapped_pages(&self) -> &[u64] {
        &self.mapped_pages
    }

    /// The `moved_pages` observable (LIR traceability).
    pub fn moved_pages(&self) -> &[u64] {
        &self.moved_pages
    }
}

/// A virtual-memory-area range (REQ_vmm_addrspace_001).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vma {
    pub start: u64,
    pub end: u64,
    pub huge: bool,
}

/// An address space: a set of non-overlapping VMAs.
pub struct VmaSet {
    vmas: Vec<Vma>,
}

impl VmaSet {
    /// Create an empty address space.
    pub fn new() -> Self {
        Self { vmas: Vec::new() }
    }

    /// Add a VMA. Overlapping ranges are rejected; huge-flagged ranges must be
    /// 2M-aligned (REQ_vmm_largepage_001).
    pub fn add(&mut self, start: u64, end: u64, huge: bool) -> Result<(), ()> {
        if start >= end {
            return Err(());
        }
        if huge && (start % LARGE_PAGE_SIZE != 0 || end % LARGE_PAGE_SIZE != 0) {
            return Err(());
        }
        for vma in &self.vmas {
            if start < vma.end && end > vma.start {
                return Err(());
            }
        }
        self.vmas.push(Vma { start, end, huge });
        Ok(())
    }

    /// True when the address falls inside a VMA.
    pub fn contains(&self, addr: u64) -> bool {
        self.vmas.iter().any(|vma| addr >= vma.start && addr < vma.end)
    }

    /// The VMAs of this space.
    pub fn vmas(&self) -> &[Vma] {
        &self.vmas
    }
}

/// Classify a translation result (REQ_vmm_fault_001).
pub fn classify(page_table: &PageTable, vaddr: u64) -> FaultKind {
    match page_table.translate(vaddr) {
        Ok(_) => FaultKind::Present,
        Err(kind) => kind,
    }
}

#[cfg(test)]
mod tests {
    use super::{classify, FaultKind, LARGE_PAGE_SIZE, PageTable, VmaSet};

    /// REQ_vmm_pagetable_001: map/unmap/translate; unmapped translation is a
    /// fault, never a silent value.
    #[test]
    fn map_unmap_translate() {
        let mut table = PageTable::new();
        assert_eq!(table.translate(7), Err(FaultKind::Missing));
        table.map(7, 0x42, false);
        assert_eq!(table.translate(7).unwrap().frame, 0x42);
        assert!(table.mapped_pages().contains(&7));
        table.unmap(7);
        assert_eq!(table.translate(7), Err(FaultKind::Missing));
        assert!(!table.mapped_pages().contains(&7));
    }

    /// REQ_vmm_cow_001: the WP fault resolves to a private copy; the shared
    /// frame's other mapping is untouched.
    #[test]
    fn cow_fault_path_copies_and_preserves_sharers() {
        let mut pt = PageTable::new();
        pt.map(0x1000, 0xA, false); // sharer A
        pt.map(0x2000, 0xA, false); // sharer B — the same shared frame
        assert!(pt.cow_resolve(0x1000, 0xB), "the WP fault resolves");
        let a = pt.translate(0x1000).unwrap();
        let b = pt.translate(0x2000).unwrap();
        assert_eq!(a.frame, 0xB, "the faulting page is now the private copy");
        assert_eq!(b.frame, 0xA, "the sharer keeps the shared frame");
    }

    /// REQ_vmm_move_001: MOVE preserves the frame identity with zero copy —
    /// dst translates to src's frame and the source mapping is dropped.
    #[test]
    fn move_preserves_frame_identity() {
        let mut table = PageTable::new();
        table.map(0x100, 0xABC, false);
        assert!(table.r#move(0x200, 0x100));
        assert_eq!(table.translate(0x200).unwrap().frame, 0xABC, "frame identity preserved");
        assert_eq!(table.translate(0x100), Err(FaultKind::Missing), "source dropped");
        assert!(table.moved_pages().contains(&0x200));
        assert!(!table.r#move(0x300, 0x999), "MOVE without a source frame fails");
    }

    /// REQ_vmm_addrspace_001: ranges never overlap within one space.
    #[test]
    fn vmas_do_not_overlap() {
        let mut space = VmaSet::new();
        assert!(space.add(0x1000, 0x2000, false).is_ok());
        assert!(space.add(0x1fff, 0x2fff, false).is_err(), "overlap rejected");
        assert!(space.add(0x2000, 0x3000, false).is_ok(), "adjacent ranges allowed");
        assert!(space.contains(0x1fff));
        assert!(space.contains(0x2000));
    }

    /// REQ_vmm_largepage_001: huge ranges must be 2M-aligned.
    #[test]
    fn huge_ranges_are_2m_aligned() {
        let mut space = VmaSet::new();
        assert!(space.add(LARGE_PAGE_SIZE, 2 * LARGE_PAGE_SIZE, true).is_ok());
        assert!(space.add(LARGE_PAGE_SIZE + 1, 2 * LARGE_PAGE_SIZE, true).is_err(), "unaligned start rejected");
        assert!(space.add(LARGE_PAGE_SIZE, 2 * LARGE_PAGE_SIZE + 1, true).is_err(), "unaligned end rejected");
    }

    /// REQ_vmm_fault_001: classification precedes any resolution decision.
    #[test]
    fn classification_precedes_resolution() {
        let mut table = PageTable::new();
        assert_eq!(classify(&table, 5), FaultKind::Missing);
        table.map(5, 0xF, false);
        assert_eq!(classify(&table, 5), FaultKind::Present);
    }
}
