//! `vfs-core` — the rliteos VFS contract layer (requirements/vfs.yaml).
//!
//! [`FileSystem`] is the trait every implementation (RHFS first) must satisfy
//! (`REQ_vfs_fs_trait_001`); [`Vfs`] owns path resolution, the bounded fd table
//! (`REQ_vfs_fd_001`), mount binding (`REQ_vfs_mount_001`), and the errno ABI
//! (`REQ_vfs_errno_001`). Implementations never see the fd table or the mount
//! table — the VFS layer stays agnostic to their internals.
//!
//! The requirement LIR names are the implementation observables: the fd set is
//! the `fds` table, and per-descriptor `offset` tracking implements
//! `offset' = offset + bytes_read`.

#![no_std]

extern crate alloc;

pub mod error;
pub mod fd_table;
pub mod fs;
pub mod path;
pub mod vfs;

pub use error::{VfsError, VfsResult};
pub use fd_table::FdTable;
pub use fs::{FileKind, FileSystem, Stat};
pub use path::normalize;
pub use vfs::Vfs;

#[cfg(test)]
mod mock_fs;

#[cfg(test)]
mod tests {
    use alloc::rc::Rc;
    use core::cell::RefCell;

    use super::mock_fs::MockFs;
    use super::{normalize, FileKind, Vfs, VfsError};

    fn new_vfs() -> (Vfs, Rc<RefCell<MockFs>>) {
        let mock = Rc::new(RefCell::new(MockFs::new()));
        let mut vfs = Vfs::new(8); // max_fds = 8
        vfs.mount("/", mock.clone()).unwrap();
        (vfs, mock)
    }

    /// Create a file in the mock (root mount: the tail drops the leading
    /// slash), then write through the VFS layer.
    fn write_file(vfs: &mut Vfs, mock: &Rc<RefCell<MockFs>>, path: &str, data: &[u8]) {
        let tail = path.trim_start_matches('/');
        mock.borrow_mut().create_file(tail, data).unwrap();
        let fd = vfs.open(path).unwrap();
        vfs.write(fd, data).unwrap();
        vfs.close(fd).unwrap();
    }

    /// REQ_vfs_open_001 + REQ_vfs_fd_001: open allocates a unique, registered fd.
    #[test]
    fn open_allocates_unique_registered_fds() {
        let (mut vfs, mock) = new_vfs();
        write_file(&mut vfs, &mock, "/a", b"x");
        write_file(&mut vfs, &mock, "/b", b"y");
        let fa = vfs.open("/a").unwrap();
        let fb = vfs.open("/b").unwrap();
        assert_ne!(fa, fb, "no double allocation");
        assert!(vfs.fds.is_open(fa) && vfs.fds.is_open(fb), "both registered in the fd table");
    }

    /// REQ_vfs_read_001: bytes_read <= count and offset advances by it.
    #[test]
    fn read_advances_offset_by_bytes_returned() {
        let (mut vfs, mock) = new_vfs();
        write_file(&mut vfs, &mock, "/f", b"hello");
        let fd = vfs.open("/f").unwrap();
        let mut buf = [0u8; 3];
        let n = vfs.read(fd, &mut buf).unwrap();
        assert_eq!((n, &buf), (3, b"hel"));
        assert_eq!(vfs.fds.offset(fd), Some(3));
        let mut buf = [0u8; 10];
        let n = vfs.read(fd, &mut buf).unwrap();
        assert_eq!(n, 2, "never more than requested; EOF caps the return");
        assert_eq!(vfs.fds.offset(fd), Some(5));
    }

    /// REQ_vfs_close_001: close frees the fd; it may be reallocated.
    #[test]
    fn close_frees_the_fd() {
        let (mut vfs, mock) = new_vfs();
        write_file(&mut vfs, &mock, "/f", b"x");
        let fd = vfs.open("/f").unwrap();
        vfs.close(fd).unwrap();
        assert!(!vfs.fds.is_open(fd));
        assert_eq!(vfs.close(fd), Err(VfsError::BadFd), "double close → EBADF");
        let fd2 = vfs.open("/f").unwrap();
        assert_eq!(fd, fd2, "the freed descriptor is reallocated");
    }

    /// REQ_vfs_errno_001: failures map to errno codes.
    #[test]
    fn errno_abi_mapping() {
        let (mut vfs, _) = new_vfs();
        assert_eq!(vfs.open("/missing").unwrap_err().errno(), 2, "ENOENT");
        let fd = 99;
        assert_eq!(vfs.read(fd, &mut [0u8; 1]).unwrap_err().errno(), 9, "EBADF");
        let mut full = Vfs::new(1);
        let full_mock = Rc::new(RefCell::new(MockFs::new()));
        full.mount("/", full_mock.clone()).unwrap();
        write_file(&mut full, &full_mock, "/a", b"1");
        write_file(&mut full, &full_mock, "/b", b"2");
        full.open("/a").unwrap();
        assert_eq!(full.open("/b").unwrap_err().errno(), 24, "EMFILE when the table is full");
    }

    /// REQ_vfs_mount_001: mount binds an implementation to a mount point.
    #[test]
    fn mount_binds_and_unmount_unbinds() {
        let mut vfs = Vfs::new(8);
        let data_mock = Rc::new(RefCell::new(MockFs::new()));
        vfs.mount("/data", data_mock.clone()).unwrap();
        // the tail under the /data mount keeps its leading slash
        data_mock.borrow_mut().create_file("/a", b"x").unwrap();
        let fd = vfs.open("/data/a").unwrap();
        vfs.write(fd, b"x").unwrap();
        vfs.close(fd).unwrap();
        assert!(vfs.open("/data/a").is_ok());
        vfs.unmount("/data").unwrap();
        assert_eq!(vfs.open("/data/a").unwrap_err().errno(), 2, "unmounted → ENOENT");
    }

    /// REQ_vfs_path_001: path normalization before lookup.
    #[test]
    fn path_normalization() {
        assert_eq!(normalize("/a/./b//c"), "/a/b/c");
        assert_eq!(normalize("/a/b/../c"), "/a/c");
        assert_eq!(normalize("//"), "/");
    }

    /// The contract gate (rliteos-vfs-test): a FileSystem implementation passes
    /// the suite through the VFS layer only — REQ_rhfs_vfs_001's target shape.
    #[test]
    fn contract_suite_through_the_vfs_layer() {
        let (mut vfs, mock) = new_vfs();
        write_file(&mut vfs, &mock, "/dir/file", b"data");
        let st = vfs.stat("/dir/file").unwrap();
        assert_eq!((st.size, st.kind), (4, FileKind::File));
        vfs.mkdir("/dir2").unwrap();
        assert_eq!(vfs.stat("/dir2").unwrap().kind, FileKind::Dir);
        vfs.unlink("/dir/file").unwrap();
        assert_eq!(vfs.open("/dir/file").unwrap_err().errno(), 2);
    }
}
