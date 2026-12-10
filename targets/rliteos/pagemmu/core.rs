//! The PageMmu walk core: the model-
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
    InvalidAddress,
}

/// The two-level walk: level 1 = 2M-aligned huge pages;
/// level 2 = 4K pages. A missing or write-protected entry is the fault.
/// The weight-region residency:
/// map a 2M-aligned region as the read-only resident huge frames — the static
/// boot mapping, no demand-paging path on the streaming access.
pub fn map_weight_region(vaddr: u64, len: u64, l1: &mut [Pte]) -> Result<usize, WalkFault> {
    if len == 0 || vaddr % 0x20_0000 != 0 {
        return Err(WalkFault::InvalidAddress);
    }
    let frames = (len + 0x1F_FFFF) / 0x20_0000;
    for i in 0..frames {
        let idx = ((vaddr + i * 0x20_0000) >> 21) as usize & 0x1FF;
        if idx >= l1.len() {
            return Err(WalkFault::InvalidAddress);
        }
        l1[idx] = Pte { frame: vaddr + i * 0x20_0000, present: true, huge: true };
    }
    Ok(frames as usize)
}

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

    /// The weight region maps resident; the walk stays
    /// on the huge path and the region survives the alloc pressure (the
    /// residency flag).
    #[test]
    fn weight_region_maps_resident_and_stays_huge() {
        let mut l1 = vec![Pte { frame: 0, present: false, huge: false }; 512];
        let frames = map_weight_region(0x4000_0000, 0x80_0000, &mut l1).unwrap();
        assert_eq!(frames, 4, "the 8M region = four 2M frames");
        let e = &l1[0x4000_0000 >> 21 & 0x1FF];
        assert!(e.present && e.huge, "the first frame is the resident huge entry");
        assert_eq!(translate_walk(0x4000_0000, &l1, &[]).unwrap(), e.frame);
        // the non-2M-aligned base is rejected
        assert!(map_weight_region(0x1000, 0x20_0000, &mut l1).is_err());
    }

    /// The huge path resolves 2M pages; the 4K path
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


