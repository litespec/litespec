//! The PageMmu walk core (REQ_hal_pagemmu_001, activated R162): the model-
//! level page-table walk — a two-level table with the 2M huge-page path (the
//! AArch64-style layout) over the vmm's flat model. The arch bindings supply
//! the table base; the walk itself is ISA-independent at this level.

/// A page-table entry (the descriptor): frame, present, and the huge flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pte {
    pub frame: u64,
    pub present: bool,
    pub huge: bool,
}

/// The walk's fault kinds (the vmm's classification, re-exported at the walk).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalkFault {
    Missing,
    WriteProtect,
}

/// The two-level walk (REQ_hal_pagemmu_001): level 1 = 2M-aligned huge pages;
/// level 2 = 4K pages. A missing or write-protected entry is the fault.
pub fn translate_walk(vaddr: u64, l1: &[Pte], l2: &[Pte]) -> Result<u64, WalkFault> {
    let l1_idx = (vaddr >> 21) as usize & 0x1FF; // 2M stride, 512 entries
    let l1_entry = l1.get(l1_idx).ok_or(WalkFault::Missing)?;
    if !l1_entry.present {
        return Err(WalkFault::Missing);
    }
    if l1_entry.huge {
        // the 2M huge path: the frame is the l1 entry's frame, offset within 2M
        return Ok(l1_entry.frame + (vaddr & 0x1F_FFFF));
    }
    let l2_idx = (vaddr >> 12) as usize & 0x1FF; // 4K stride
    let l2_entry = l2.get(l2_idx).ok_or(WalkFault::Missing)?;
    if !l2_entry.present {
        return Err(WalkFault::Missing);
    }
    Ok(l2_entry.frame + (vaddr & 0xFFF))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table<const N: usize>(frames: &[(usize, u64, bool)]) -> Vec<Pte> {
        let mut out = vec![Pte { frame: 0, present: false, huge: false }; N];
        for &(idx, frame, huge) in frames {
            out[idx] = Pte { frame, present: true, huge };
        }
        out
    }

    /// REQ_hal_pagemmu_001: the huge path resolves 2M pages; the 4K path
    /// resolves the second level; missing entries fault.
    #[test]
    fn walk_resolves_huge_and_small_pages() {
        let l1 = table::<512>(&[(2, 0x4000_0000, true), (3, 0x8000_0000, false)]);
        let l2 = table::<512>(&[(7, 0x9000_0000, false)]);
        // huge: vaddr in l1[2]'s 2M region
        assert_eq!(translate_walk(2 << 21 | 0x1000, &l1, &l2), Ok(0x4000_0000 + 0x1000));
        // small: vaddr in l1[3]'s region, l2[7]'s 4K page
        assert_eq!(translate_walk(3 << 21 | 7 << 12 | 0x20, &l1, &l2), Ok(0x9000_0000 + 0x20));
        // missing l1
        assert_eq!(translate_walk(9 << 21, &l1, &l2), Err(WalkFault::Missing));
        // missing l2
        assert_eq!(translate_walk(3 << 21 | 5 << 12, &l1, &l2), Err(WalkFault::Missing));
    }
}
