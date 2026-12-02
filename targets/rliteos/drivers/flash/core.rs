//! `flash` — the portable flash core (requirements/drivers_flash.yaml).
//!
//! REQ_flash_erase_001 (block-aligned, idempotent erase — the LIR's `erased`
//! set) and REQ_flash_write_001 (program a page within an erased block —
//! programming requires the target block to be erased first).

#![no_std]

extern crate alloc;

use alloc::vec::Vec;

/// The register surface a flash device exposes (bindings carry no addresses).
pub trait FlashRegisterSet {
    /// Erase one block (the block number, device-aligned by the core).
    fn erase_block(&mut self, block: u32);
    /// Program one page (block, page, word of data).
    fn program_page(&mut self, block: u32, page: u32, data: u32);
}

/// The portable flash state machine.
pub struct FlashCore<R: FlashRegisterSet> {
    regs: R,
    /// The LIR's `erased` set — erased block numbers.
    erased: Vec<u32>,
    /// Pages programmed since the last erase, per block (block, page).
    programmed: Vec<(u32, u32)>,
    /// The device's block count (LIR's `blocks`).
    block_count: u32,
}

/// Flash operation errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlashError {
    /// The address is not block/page-aligned.
    Misaligned,
    /// The target block is not erased (write into an unerased block).
    NotErased,
    /// The page is already programmed.
    AlreadyProgrammed,
}

impl<R: FlashRegisterSet> FlashCore<R> {
    /// Wrap a register set; `block_count` is the device's capacity.
    pub fn new(regs: R, block_count: u32) -> Self {
        Self { regs, erased: Vec::new(), programmed: Vec::new(), block_count }
    }

    /// Erase one aligned block (REQ_flash_erase_001). Idempotent: erasing an
    /// already-erased block is a no-op that keeps the set unchanged.
    pub fn erase(&mut self, block: u32) -> Result<(), FlashError> {
        if block >= self.block_count {
            return Err(FlashError::Misaligned);
        }
        self.regs.erase_block(block);
        if !self.erased.contains(&block) {
            self.erased.push(block);
        }
        self.programmed.retain(|&(b, _)| b != block);
        Ok(())
    }

    /// Program a page within an erased block (REQ_flash_write_001). Requires
    /// the block to be erased; programming an already-programmed page fails.
    pub fn program(&mut self, block: u32, page: u32, data: u32) -> Result<(), FlashError> {
        if block >= self.block_count {
            return Err(FlashError::Misaligned);
        }
        if !self.erased.contains(&block) {
            return Err(FlashError::NotErased);
        }
        if self.programmed.contains(&(block, page)) {
            return Err(FlashError::AlreadyProgrammed);
        }
        self.regs.program_page(block, page, data);
        self.programmed.push((block, page));
        Ok(())
    }

    /// The LIR's `erased` observable.
    pub fn erased(&self) -> Vec<u32> {
        self.erased.clone()
    }

    /// The LIR's `blocks` count.
    pub fn blocks(&self) -> u32 {
        self.block_count
    }

    /// True when every erased block is within the device (erased ⊆ blocks).
    pub fn erased_subset_holds(&self) -> bool {
        self.erased.iter().all(|&b| b < self.block_count)
    }

    /// Reclaim the raw register handle.
    pub fn free(self) -> R {
        self.regs
    }
}

#[cfg(test)]
mod tests {
    use super::{FlashCore, FlashError, FlashRegisterSet};
    use alloc::vec;
    use alloc::vec::Vec;

    struct MockRegs {
        erases: Vec<u32>,
        programs: Vec<(u32, u32, u32)>,
    }
    impl FlashRegisterSet for MockRegs {
        fn erase_block(&mut self, block: u32) {
            self.erases.push(block);
        }
        fn program_page(&mut self, block: u32, page: u32, data: u32) {
            self.programs.push((block, page, data));
        }
    }

    /// REQ_flash_erase_001: erase is aligned and idempotent.
    #[test]
    fn erase_is_aligned_and_idempotent() {
        let mut core = FlashCore::new(MockRegs { erases: vec![], programs: vec![] }, 8);
        core.erase(3).unwrap();
        assert_eq!(core.erased(), vec![3]);
        core.erase(3).unwrap(); // idempotent
        assert_eq!(core.erased(), vec![3], "erasing an erased block keeps the set unchanged");
        assert_eq!(core.erase(9), Err(FlashError::Misaligned), "out-of-range block rejected");
        assert!(core.erased_subset_holds());
    }

    /// REQ_flash_write_001: programming requires the block to be erased.
    #[test]
    fn program_requires_an_erased_block() {
        let mut core = FlashCore::new(MockRegs { erases: vec![], programs: vec![] }, 8);
        assert_eq!(core.program(2, 0, 0xDEAD), Err(FlashError::NotErased));
        core.erase(2).unwrap();
        assert!(core.program(2, 0, 0xDEAD).is_ok());
        assert_eq!(core.program(2, 0, 0xBEEF), Err(FlashError::AlreadyProgrammed), "page already programmed");
    }

    /// A re-erase clears the programmed pages of the block.
    #[test]
    fn re_erase_clears_programmed_pages() {
        let mut core = FlashCore::new(MockRegs { erases: vec![], programs: vec![] }, 8);
        core.erase(1).unwrap();
        core.program(1, 0, 0x1).unwrap();
        core.program(1, 1, 0x2).unwrap();
        core.erase(1).unwrap();
        assert!(core.program(1, 0, 0x3).is_ok(), "the block is reprogrammable after re-erase");
    }
}
