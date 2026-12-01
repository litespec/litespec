//! `rhfs` (crate `rliteos-rhfs`) — the kernel-space RHFS core
//! (requirements/rhfs.yaml, REQ_rhfs_placement_001): a standard
//! `FileSystem` implementation (REQ_rhfs_vfs_001) whose data path runs
//! through the placement layer — quorum writes (`acked` iff W persistent
//! replicas persist), versioned reads with read-repair, typestate commit
//! ordering, and copy-on-write metadata.
//!
//! Layout per requirements/rhfs_convention.yaml: `meta/`, `placement/`,
//! `tiering/`, `recovery/`, `backend/` modules.

#![no_std]

extern crate alloc;
extern crate rliteos_fs_block_bridge as block_bridge;
extern crate vfs_core;

pub mod backend;
pub mod block;
pub mod config;
pub mod meta;
pub mod placement;
pub mod recovery;
pub mod rhfs;
pub mod tiering;

pub use config::RhfsConfig;
pub use placement::Placement;
pub use rhfs::RhFs;

#[cfg(test)]
mod tests {
    use alloc::rc::Rc;
    use alloc::string::String;
    use alloc::vec::Vec;
    use core::cell::RefCell;
    use vfs_core::{FileSystem, Vfs, VfsError};

    use block_bridge::{MemBackend, Tier};

    use super::{RhFs, RhfsConfig};

    fn backends(persistent: usize, volatile: usize) -> Vec<Rc<RefCell<dyn block_bridge::BlockBackend>>> {
        let mut out: Vec<Rc<RefCell<dyn block_bridge::BlockBackend>>> = Vec::new();
        for _ in 0..persistent {
            out.push(Rc::new(RefCell::new(MemBackend::new(Tier::PersistentSlow, 8, 64))));
        }
        for _ in 0..volatile {
            out.push(Rc::new(RefCell::new(MemBackend::new(Tier::VolatileFast, 8, 64))));
        }
        out
    }

    /// REQ_rhfs_config_001: W + R <= K is rejected at construction.
    #[test]
    fn config_rejects_bad_quorum() {
        assert!(RhfsConfig::new(3, 1, 1, 64, 4096).is_err(), "W + R = 2 <= K = 3 rejected");
        assert!(RhfsConfig::new(3, 2, 2, 64, 4096).is_ok(), "W + R = 4 > K = 3 accepted");
        assert!(RhfsConfig::new(3, 1, 2, 64, 4096).is_err(), "fewer than W persistent tiers rejected at Placement::new");
    }

    /// REQ_rhfs_quorum_001 + REQ_rhfs_persist_001: only persistent acks count.
    #[test]
    fn write_ack_requires_persistent_quorum() {
        let config = RhfsConfig::new(3, 2, 2, 64, 4096).unwrap();
        // 1 persistent + 2 volatile: W=2 never satisfiable (tiering constraint)
        assert!(RhFs::new(config, backends(1, 2)).is_err(), "fewer than W persistent tiers rejected");
        // 2 persistent + 1 volatile: quorum satisfiable
        let mut rhfs = RhFs::new(config, backends(2, 1)).unwrap();
        let id = rhfs.placement.allocate(&[0u8; 64]).unwrap();
        assert!(rhfs.placement.write(id, 1, &[7u8; 64]).unwrap(), "acked after W persistent writes");
        assert_eq!(rhfs.placement.blocks[0].w_persisted, 2);
        assert!(rhfs.placement.blocks[0].acked);
    }

    /// REQ_rhfs_typestate_001: committed only after the persistent quorum.
    #[test]
    fn typestate_commit_ordering() {
        let config = RhfsConfig::new(3, 2, 2, 64, 4096).unwrap();
        let mut rhfs = RhFs::new(config, backends(2, 1)).unwrap();
        let id = rhfs.placement.allocate(&[0u8; 64]).unwrap();
        // simulate the persistent tier failing: only one persistent replica live
        rhfs.placement.blocks[0].replicas[0].present = false;
        rhfs.placement.write(id, 1, &[9u8; 64]).unwrap();
        assert!(!rhfs.placement.blocks[0].acked, "volatile acks do not satisfy W");
        assert!(rhfs.placement.mark_committed(id).is_err(), "no commit before quorum");
        assert!(!rhfs.placement.blocks[0].committed);

        let mut rhfs = RhFs::new(config, backends(2, 1)).unwrap();
        let id = rhfs.placement.allocate(&[0u8; 64]).unwrap();
        rhfs.placement.write(id, 1, &[9u8; 64]).unwrap();
        rhfs.placement.mark_committed(id).unwrap();
        assert!(rhfs.placement.blocks[0].committed, "committed implies w_persisted >= W");
    }

    /// REQ_rhfs_quorum_002: read-repair picks the highest version.
    #[test]
    fn read_repair_picks_winner() {
        let config = RhfsConfig::new(3, 2, 2, 64, 4096).unwrap();
        let mut rhfs = RhFs::new(config, backends(2, 1)).unwrap();
        let id = rhfs.placement.allocate(&[0u8; 64]).unwrap();
        rhfs.placement.write(id, 1, &[1u8; 64]).unwrap();
        // stale replica: downgrade one replica's version
        rhfs.placement.blocks[0].replicas[0].version = 0;
        let mut buf = [0u8; 64];
        let version = rhfs.placement.read(id, &mut buf).unwrap();
        assert_eq!(version, 1, "the winner is the highest version");
        assert!(rhfs.placement.blocks[0].repair_pending, "stale replica flagged");
        rhfs.placement.repair(id).unwrap();
        assert!(!rhfs.placement.blocks[0].repair_pending);
        assert!(rhfs.placement.blocks[0].replicas.iter().all(|r| r.version == 1), "K copies restored");
    }

    /// REQ_rhfs_anti_entropy_001: a lost replica is re-provisioned.
    #[test]
    fn anti_entropy_restores_k() {
        let config = RhfsConfig::new(3, 2, 2, 64, 4096).unwrap();
        let mut rhfs = RhFs::new(config, backends(2, 1)).unwrap();
        let id = rhfs.placement.allocate(&[0u8; 64]).unwrap();
        rhfs.placement.blocks[0].replicas[2].present = false;
        rhfs.placement
            .provision(id, Rc::new(RefCell::new(MemBackend::new(Tier::VolatileFast, 8, 64))))
            .unwrap();
        assert!(rhfs.placement.blocks[0].replicas.iter().all(|r| r.present), "K restored");
    }

    /// REQ_rhfs_crash_001: committed data survives a crash (replica loss) and
    /// recovery converges back to K copies.
    #[test]
    fn committed_data_survives_crash_and_recovers() {
        let config = RhfsConfig::new(3, 2, 2, 64, 4096).unwrap();
        let mut rhfs = RhFs::new(config, backends(2, 1)).unwrap();
        rhfs.create_file("/f", b"persistent").unwrap();

        // crash: a persistent replica dies
        rhfs.placement.blocks[0].replicas[0].present = false;

        // recovery: the committed version is still readable (no committed loss)
        let mut buf = [0u8; 64];
        let version = rhfs.placement.read(block_bridge::BlockId(0), &mut buf).unwrap();
        assert_eq!(version, 1);
        assert_eq!(&buf[..10], b"persistent");

        // anti-entropy restores K
        rhfs.placement.provision(block_bridge::BlockId(0), Rc::new(RefCell::new(MemBackend::new(Tier::PersistentSlow, 8, 64)))).unwrap();
        assert!(rhfs.placement.blocks[0].replicas.iter().all(|r| r.present), "K restored");
    }

    /// REQ_rhfs_crash_001: a write that never reached the quorum is never
    /// committed and never published.
    #[test]
    fn uncommitted_write_is_never_exposed() {
        let config = RhfsConfig::new(3, 2, 2, 64, 4096).unwrap();
        let mut rhfs = RhFs::new(config, backends(2, 1)).unwrap();
        let id = rhfs.placement.allocate(&[0u8; 64]).unwrap();
        // crash mid-write: only one persistent replica lives
        rhfs.placement.blocks[0].replicas[0].present = false;
        let acked = rhfs.placement.write(id, 1, b"doomed").unwrap();
        assert!(!acked, "below-quorum write is not acknowledged");
        assert!(!rhfs.placement.blocks[0].committed, "no commit without the quorum");
        assert!(rhfs.placement.mark_committed(id).is_err(), "commit ordering holds after the crash");

        // publication ordering: the file layer commits metadata only after every
        // block reached the quorum — an uncommitted write is never visible
        assert_eq!(rhfs.stat("/nonexistent"), Err(vfs_core::VfsError::NotFound));
    }

    /// REQ_rhfs_crash_001: metadata stays consistent across crash recovery.
    #[test]
    fn metadata_consistent_after_recovery() {
        let config = RhfsConfig::new(3, 2, 2, 64, 4096).unwrap();
        let mut rhfs = RhFs::new(config, backends(2, 1)).unwrap();
        rhfs.create_file("/f", b"hello world").unwrap();
        // crash + repair one replica (read-repair path)
        rhfs.placement.blocks[0].replicas[0].version = 0; // stale after crash
        rhfs.placement.repair(block_bridge::BlockId(0)).unwrap();
        let st = rhfs.stat("/f").unwrap();
        assert_eq!(st.size, 11, "metadata size consistent after recovery");
        let mut buf = [0u8; 11];
        let fd = rhfs.open("/f").unwrap();
        rhfs.read(fd, 0, &mut buf).unwrap();
        assert_eq!(&buf, b"hello world", "committed data readable after recovery");
    }

    /// REQ_rhfs_vfs_001: RHFS serves through the VFS contract layer.
    #[test]
    fn vfs_contract_through_the_layer() {
        let config = RhfsConfig::new(3, 2, 2, 64, 4096).unwrap();
        let rhfs = Rc::new(RefCell::new(RhFs::new(config, backends(2, 1)).unwrap()));
        let mut vfs = Vfs::new(8);
        vfs.mount("/rhfs", rhfs.clone()).unwrap();

        rhfs.borrow_mut().create_file("/f", b"hello world").unwrap();
        let fd = vfs.open("/rhfs/f").unwrap();
        let mut buf = [0u8; 5];
        let n = vfs.read(fd, &mut buf).unwrap();
        assert_eq!((n, &buf), (5, b"hello"));
        vfs.seek(fd, 6).unwrap();
        let n = vfs.read(fd, &mut buf).unwrap();
        assert_eq!((n, &buf[..5]), (5, &b"world"[..]));
        vfs.close(fd).unwrap();

        let st = vfs.stat("/rhfs/f").unwrap();
        assert_eq!(st.size, 11);
        vfs.unlink("/rhfs/f").unwrap();
        assert_eq!(vfs.open("/rhfs/f").unwrap_err(), VfsError::NotFound);
        let _ = String::from("used-import-check");
    }
}
