//! The musl-style libc layer (REQ_libc_surface_001 + REQ_libc_binding_001 +
//! REQ_libc_errno_001, M2, activated after the seam): the census's measured
//! wrapper set, each binding 1:1 to the frozen syscall table, with the C
//! errno translation (the negative-errno return becomes errno + -1).
//!
//! Model-level: the wrappers carry the dispatch through the seam core; the
//! handlers behind the seam are the per-owner activation steps.

#![no_std]

extern crate alloc;
extern crate syscall;

/// The thread-local errno slot (the C convention's `errno`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Errno(pub isize);

static mut ERRNO: isize = 0;

/// Read the current errno (the translation's output).
pub fn get_errno() -> isize {
    unsafe { ERRNO }
}

/// Translate a seam return: negative → errno + -1 (the C convention).
fn translate(ret: isize) -> isize {
    if ret < 0 {
        unsafe { ERRNO = -ret };
        -1
    } else {
        ret
    }
}

/// One wrapper (the pattern every function below follows): the 1:1 binding
/// to its frozen number + the translation.
macro_rules! wrapper {
    ($name:ident, $number:expr) => {
        pub fn $name(args: &syscall::Regs) -> isize {
            translate(syscall::dispatch($number, args))
        }
    };
}

// the mm family
wrapper!(mmap, 9);
wrapper!(mprotect, 10);
wrapper!(munmap, 11);
wrapper!(brk, 12);
wrapper!(madvise, 28);
wrapper!(mlock, 149);
wrapper!(munlock, 150);
wrapper!(mlockall, 151);

// the fs family
wrapper!(read, 0);
wrapper!(write, 1);
wrapper!(close, 3);
wrapper!(lseek, 8);
wrapper!(pread64, 17);
wrapper!(readv, 19);
wrapper!(writev, 20);
wrapper!(access, 21);
wrapper!(fcntl, 72);
wrapper!(getdents64, 217);
wrapper!(openat, 257);
wrapper!(statx, 332);

// the process family
wrapper!(clone, 56);
wrapper!(exit, 60);
wrapper!(wait4, 61);
wrapper!(clone3, 435);
wrapper!(exit_group, 231);

// the sync/misc family
wrapper!(sched_yield, 24);
wrapper!(futex, 202);
wrapper!(epoll_create, 213);
wrapper!(epoll_ctl, 233);
wrapper!(epoll_wait, 232);
wrapper!(poll, 7);
wrapper!(gettid, 186);
wrapper!(rseq, 334);
wrapper!(membarrier, 324);
wrapper!(getrandom, 318);
wrapper!(prctl, 157);
wrapper!(arch_prctl, 158);
wrapper!(prlimit64, 302);
wrapper!(set_tid_address, 218);
wrapper!(set_robust_list, 273);
wrapper!(clock_gettime, 228);

// the socket family
wrapper!(socket, 41);
wrapper!(connect, 42);
wrapper!(sendmsg, 46);
wrapper!(recvmsg, 47);
wrapper!(bind, 49);
wrapper!(socketpair, 53);
wrapper!(accept4, 288);

// the three services
wrapper!(userfaultfd, 323);
wrapper!(io_uring_setup, 425);
wrapper!(io_uring_enter, 426);
wrapper!(bpf, 321);

/// The 1:1 binding invariant (REQ_libc_binding_001): every wrapper's number
/// resolves in the frozen table and round-trips to itself.
pub fn bindings_are_one_to_one() -> bool {
    let numbers: [(u16, u16); 52] = [
        (9, 9), (10, 10), (11, 11), (12, 12), (28, 28), (149, 149), (150, 150), (151, 151),
        (0, 0), (1, 1), (3, 3), (8, 8), (17, 17), (19, 19), (20, 20), (21, 21), (72, 72),
        (217, 217), (257, 257), (332, 332), (56, 56), (60, 60), (61, 61), (435, 435),
        (231, 231), (24, 24), (202, 202), (213, 213), (233, 233), (232, 232), (7, 7),
        (186, 186), (334, 334), (324, 324), (318, 318), (157, 157), (158, 158),
        (302, 302), (218, 218), (273, 273), (228, 228), (41, 41), (42, 42), (46, 46),
        (47, 47), (49, 49), (53, 53), (288, 288), (323, 323), (425, 425), (426, 426),
        (321, 321),
    ];
    let mut ok = true;
    for &(number, expected) in &numbers {
        match syscall::syscall_from_number(number) {
            Some(variant) => {
                if variant as u16 != expected {
                    ok = false;
                }
            }
            None => ok = false,
        }
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    /// REQ_libc_binding_001: every wrapper binds 1:1 to the frozen table.
    #[test]
    fn the_wrappers_bind_one_to_one() {
        assert!(bindings_are_one_to_one());
    }

    /// REQ_libc_errno_001: the negative-errno translation sets errno and
    /// returns -1 (the C convention).
    #[test]
    fn the_errno_translation_is_musl_compatible() {
        let ret = translate(syscall::errno::EINVAL);
        assert_eq!(ret, -1);
        assert_eq!(get_errno(), 22, "errno = EINVAL (22)");
    }

    /// A wrapper dispatches through the seam (the known pass-through).
    #[test]
    fn a_wrapper_dispatches_through_the_seam() {
        let regs = syscall::Regs::default();
        assert_eq!(sched_yield(&regs), 0, "the wrapper dispatches through the seam");
    }
}
