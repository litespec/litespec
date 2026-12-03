//! `kernel_mm` — the memory-pool core (requirements/kernel_mm.yaml).
//!
//! The kernel-side pool model the VMM, uffd staging, and the process TCBs
//! consume: allocation returns a block at least as large as the request
//! (REQ_mm_alloc_001), free returns the block to the pool (REQ_mm_free_001),
//! and the free list stays ordered by size (REQ_mm_pool_invariant_001 — the
//! LIR's `free_list` is the implementation's observable).

#![no_std]

extern crate alloc;

use alloc::vec::Vec;

/// One pool block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    pub offset: u64,
    pub size: u64,
    pub free: bool,
    /// Reuse generation (REQ_mm_uaf_001): bumped on every free, so a stale
    /// handle from before the reuse can never be mistaken for the new owner.
    pub gen: u64,
}

/// A generation-tagged allocation handle (REQ_mm_uaf_001): the UAF guard —
/// a stale handle's generation no longer matches after a free + reuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocHandle {
    pub offset: u64,
    pub gen: u64,
}

/// A fixed block pool over a byte region.
pub struct BlockPool {
    blocks: Vec<Block>,
    /// The LIR's `free_list` — free block indices, ordered by size.
    free_list: Vec<usize>,
}

impl BlockPool {
    /// Create an empty pool.
    pub fn new() -> Self {
        Self { blocks: Vec::new(), free_list: Vec::new() }
    }

    /// Initialize the pool from a region of block sizes (in order).
    pub fn init(&mut self, region: &[(u64, u64)]) {
        for (offset, size) in region {
            self.blocks.push(Block { offset: *offset, size: *size, free: true, gen: 0 });
        }
        self.rebuild_free_list();
    }

    /// Rebuild the free list, ordered by size (the invariant's maintenance).
    fn rebuild_free_list(&mut self) {
        self.free_list = (0..self.blocks.len()).filter(|&i| self.blocks[i].free).collect();
        self.free_list.sort_by(|&a, &b| self.blocks[a].size.cmp(&self.blocks[b].size));
    }

    /// Allocate a block at least as large as the request (first fit on the
    /// size-ordered free list); None when nothing fits.
    pub fn alloc(&mut self, size: u64) -> Option<u64> {
        let idx = *self.free_list.iter().find(|&&i| self.blocks[i].size >= size)?;
        self.blocks[idx].free = false;
        self.rebuild_free_list();
        Some(self.blocks[idx].offset)
    }

    /// Allocate with a generation-tagged handle (REQ_mm_uaf_001).
    pub fn alloc_handled(&mut self, size: u64) -> Option<AllocHandle> {
        let offset = self.alloc(size)?;
        let gen = self.blocks.iter().find(|b| b.offset == offset).map(|b| b.gen).unwrap_or(0);
        Some(AllocHandle { offset, gen })
    }

    /// Free a generation-tagged handle: the generation must match the block's
    /// current one — a stale (post-reuse) handle is rejected, so a use-after-
    /// free can never free or corrupt the block's new owner.
    pub fn free_handled(&mut self, handle: AllocHandle) -> bool {
        let Some(idx) = self.blocks.iter().position(|b| b.offset == handle.offset) else {
            return false;
        };
        if self.blocks[idx].free || self.blocks[idx].gen != handle.gen {
            return false;
        }
        self.blocks[idx].free = true;
        self.blocks[idx].gen = self.blocks[idx].gen.wrapping_add(1);
        self.coalesce();
        self.rebuild_free_list();
        true
    }

    /// Free a block back to the pool, then coalesce adjacent free blocks
    /// (REQ_mm_frag_001 — the LiteOS OsMemMergeNode semantics): merged
    /// neighbors satisfy contiguous requests of the combined size.
    pub fn free(&mut self, offset: u64) -> bool {
        let Some(idx) = self.blocks.iter().position(|b| b.offset == offset) else {
            return false;
        };
        if self.blocks[idx].free {
            return false;
        }
        self.blocks[idx].free = true;
        self.coalesce();
        self.rebuild_free_list();
        true
    }

    /// Merge every run of adjacent free blocks (address order, in place).
    fn coalesce(&mut self) {
        let mut i = 0;
        while i + 1 < self.blocks.len() {
            if self.blocks[i].free && self.blocks[i + 1].free
                && self.blocks[i].offset + self.blocks[i].size == self.blocks[i + 1].offset
            {
                self.blocks[i].size += self.blocks[i + 1].size;
                self.blocks.remove(i + 1);
                // stay on the same index: another neighbor may be adjacent
                continue;
            }
            i += 1;
        }
    }

    /// The LIR's `free_list` observable: free block sizes in order.
    pub fn free_list(&self) -> Vec<u64> {
        self.free_list.iter().map(|&i| self.blocks[i].size).collect()
    }

    /// True when every free-list entry is a free block (invariant sanity).
    pub fn free_list_ordered_by_size(&self) -> bool {
        self.free_list.windows(2).all(|w| self.blocks[w[0]].size <= self.blocks[w[1]].size)
    }
}

#[cfg(test)]
mod tests {
    use super::BlockPool;
    use alloc::vec;

    /// REQ_mm_alloc_001: the returned block is at least as large as the request.
    #[test]
    fn alloc_returns_a_block_larger_than_the_request() {
        let mut pool = BlockPool::new();
        pool.init(&[(0x0, 16), (0x10, 32), (0x30, 64)]);
        let block = pool.alloc(20).unwrap();
        assert_eq!(block, 0x10, "first fit picks the smallest block >= the request");
        assert_eq!(pool.alloc(40).unwrap(), 0x30);
        assert!(pool.alloc(100).is_none(), "nothing fits the oversized request");
    }

    /// REQ_mm_free_001: free returns the block; reuse works.
    #[test]
    fn free_returns_the_block_and_reuse_works() {
        let mut pool = BlockPool::new();
        pool.init(&[(0x0, 16), (0x10, 32)]);
        let block = pool.alloc(8).unwrap();
        assert!(pool.free(block));
        assert!(pool.free(block) == false, "double free rejected");
        assert!(pool.alloc(8).is_some(), "the freed block is reusable");
    }

    /// REQ_mm_pool_invariant_001: the free list stays ordered by size across
    /// alloc/free churn.
    #[test]
    fn free_list_stays_ordered_by_size() {
        let mut pool = BlockPool::new();
        pool.init(&[(0x0, 64), (0x80, 16), (0xA0, 32)]);  // gaps: no adjacency
        assert_eq!(pool.free_list(), vec![16, 32, 64], "initial order by size");
        let taken = pool.alloc(30).unwrap();
        assert_eq!(pool.free_list(), vec![16, 64], "alloc removes the taken block");
        pool.free(taken);
        assert!(pool.free_list_ordered_by_size());
        assert_eq!(pool.free_list(), vec![16, 32, 64], "free restores the order");
    }

    /// REQ_mm_uaf_001: a stale handle is rejected after a free + reuse — the
    /// use-after-free can neither free nor corrupt the block's new owner.
    #[test]
    fn stale_handles_are_rejected_after_reuse() {
        let mut pool = BlockPool::new();
        pool.init(&[(0x0, 16)]);
        let h1 = pool.alloc_handled(8).unwrap();
        assert_eq!(h1.gen, 0);
        assert!(pool.free_handled(h1));
        let h2 = pool.alloc_handled(8).unwrap();
        assert_eq!(h2.offset, h1.offset, "the block is reused");
        assert_ne!(h2.gen, h1.gen, "the generation bumped on reuse");
        assert!(!pool.free_handled(h1), "the stale handle is rejected");
        assert!(pool.free_handled(h2), "the current handle still works");
        assert!(pool.free_list_ordered_by_size());
    }

    /// REQ_mm_frag_001: adjacent freed blocks coalesce — a contiguous request
    /// of the combined size succeeds (the reference's OsMemMergeNode fix).
    #[test]
    fn adjacent_frees_coalesce_against_fragmentation() {
        let mut pool = BlockPool::new();
        pool.init(&[(0x0, 8), (0x8, 8), (0x10, 8)]);
        // interleaved churn: allocate two, free all three
        let a = pool.alloc(4).unwrap();
        let b = pool.alloc(4).unwrap();
        pool.free(a);
        pool.free(b);
        pool.free(0x10);
        assert_eq!(pool.free_list(), vec![24], "the three neighbors merged into one block");
        assert!(pool.alloc(20).is_some(), "the combined block satisfies the contiguous request");
        assert!(pool.free_list_ordered_by_size());
    }

    /// Alloc/free churn preserves the invariant.
    #[test]
    fn invariant_holds_across_churn() {
        let mut pool = BlockPool::new();
        pool.init(&[(0x0, 8), (0x10, 128), (0x100, 16), (0x120, 64)]);  // gaps: no adjacency
        let a = pool.alloc(64).unwrap();
        let b = pool.alloc(4).unwrap();
        pool.free(a);
        pool.free(b);
        assert!(pool.free_list_ordered_by_size());
        assert_eq!(pool.free_list().len(), 4);
    }
}
