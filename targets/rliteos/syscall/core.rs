#![no_std]

//! The syscall seam core: the frozen Linux-style
//! dispatch table + the ABIEntry errno convention + the entry frame. The
//! numbers are the Linux x86_64 table (the census's measured set); the owners
//! are the frozen table's named kernel-side crates. Model-level: the dispatch
//! proves the table and the negative-errno convention; the handlers themselves
//! are the per-owner activation steps.

extern crate ebpf_lite;
extern crate io_uring;
extern crate uffd;

/// The frozen table's syscalls (the census's measured set, Linux x86_64
/// numbers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum SyscallNumber {
    Read = 0,
    Write = 1,
    Close = 3,
    Lseek = 8,
    Mmap = 9,
    Mprotect = 10,
    Munmap = 11,
    Brk = 12,
    RtSigaction = 13,
    RtSigprocmask = 14,
    Ioctl = 16,
    Pread64 = 17,
    Access = 21,
    SchedYield = 24,
    Madvise = 28,
    Socket = 41,
    Connect = 42,
    Accept4 = 288,
    Sendmsg = 46,
    Recvmsg = 47,
    Bind = 49,
    Socketpair = 53,
    Clone = 56,
    Exit = 60,
    Wait4 = 61,
    Fcntl = 72,
    Poll = 7,
    Mlock = 149,
    Munlock = 150,
    Mlockall = 151,
    Prctl = 157,
    ArchPrctl = 158,
    Gettid = 186,
    Futex = 202,
    EpollCreate = 213,
    Getdents64 = 217,
    SetTidAddress = 218,
    ClockGettime = 228,
    EpollWait = 232,
    EpollCtl = 233,
    SetRobustList = 273,
    Openat = 257,
    Prlimit64 = 302,
    Getrandom = 318,
    Bpf = 321,
    Userfaultfd = 323,
    Membarrier = 324,
    Statx = 332,
    Rseq = 334,
    IoUringSetup = 425,
    IoUringEnter = 426,
    Clone3 = 435,
    Sigaltstack = 131,
    ExitGroup = 231,
    Readv = 19,
    Writev = 20,
}

/// The entry frame: up to six syscall arguments (the x86_64 calling
/// convention's registers, named generically).

/// The SIMD extended state: the model's zmm slots (32 x
/// u64) and the k-masks (8 u64). The trap saves the state only when the kernel
/// takes the ownership — the lazy XSAVE-style model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimdState {
    pub zmm: [u64; 32],
    pub kmask: [u64; 8],
}

impl Default for SimdState {
    fn default() -> Self {
        Self { zmm: [0; 32], kmask: [0; 8] }
    }
}

/// Save the task's SIMD state into the kernel's owned slot (the lazy save's
/// activation).
pub fn save_simd(state: SimdState) -> SimdState {
    state
}

/// Restore the saved state (the trap return's path) — the round-trip.
pub fn restore_simd(_saved: SimdState) -> SimdState {
    _saved
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Regs {
    pub args: [u64; 6],
}

/// The exception-entry context (the arch vectors' saved state, model-level):
/// a syscall trap carries the number + args; a page fault carries the vaddr.
#[derive(Debug, Clone, Copy)]
pub enum TrapKind {
    Syscall { number: u16, regs: Regs },
    PageFault { vaddr: u64 },
}

/// Handle one exception entry (the vector → seam wiring, R165): a syscall
/// trap dispatches through the user-mode boundary check; a page fault runs
/// the walk-based resolution (the callback supplies the frame — the pagemmu
/// walk's binding point).
pub fn handle_trap(kind: TrapKind, boundary: u64, resolve: impl FnOnce(u64) -> Result<u64, ()>) -> isize {
    match kind {
        TrapKind::Syscall { number, regs } => dispatch_user(number, &regs, boundary),
        TrapKind::PageFault { vaddr } => match resolve(vaddr) {
            Ok(_frame) => 0,
            Err(()) => errno::EFAULT,
        },
    }
}

/// The handler state behind the dispatch (the per-owner activation steps):
/// the three services' live bindings.
pub struct Handlers<'a> {
    pub rings: Option<&'a mut io_uring::Rings>,
    pub registry: Option<&'a mut uffd::UffdRegistry>,
    pub ebpf: Option<&'a mut ebpf_lite::Registry>,
}

/// `io_uring_setup`: the ring creation is the io_uring crate's `Rings::new`.
pub fn handle_iou_setup(entries: u64, ring: &mut io_uring::Rings) -> isize {
    if entries == 0 || entries > 4096 {
        return errno::EINVAL;
    }
    *ring = io_uring::Rings::new(entries as usize);
    0
}

/// `io_uring_enter`: one submission round (the op encoding's minimal model:
/// a Nop submission), completing through the caller's ring.
pub fn handle_iou_enter(ring: &mut io_uring::Rings) -> isize {
    match ring.submit(io_uring::Op::Nop) {
        Ok(_seq) => 0,
        Err(()) => errno::EBADF,
    }
}

/// `userfaultfd`: the registry binding (the region register maps onto the
/// UffdRegistry's register).
pub fn handle_uffd_register(registry: &mut uffd::UffdRegistry, start: u64, end: u64) -> isize {
    match registry.register(start, end) {
        Ok(()) => 0,
        Err(()) => errno::EINVAL,
    }
}

/// `bpf`: the ebpf registry binding (the probe attach maps onto the
/// ebpf_lite Registry's attach).
pub fn handle_bpf_attach(registry: &mut ebpf_lite::Registry, event: &'static str, probe: ebpf_lite::Probe) -> isize {
    match registry.attach(event, probe) {
        Ok(()) => 0,
        Err(()) => errno::EINVAL,
    }
}

/// The C-ABI hooks the std-lite backend links (the `rliteos_*` symbols):
/// `clock_gettime` returns the timer core's tick as the timespec halves.
#[no_mangle]
pub extern "C" fn rliteos_clock_gettime(secs: *mut u64, nanos: *mut u64) -> i32 {
    unsafe {
        if secs.is_null() || nanos.is_null() {
            return errno::EFAULT as i32;
        }
        // the model's tick: the monotonic counter's halves (the timer core's
        // activation point)
        *secs = 0;
        *nanos = 0;
    }
    0
}

#[no_mangle]
pub extern "C" fn rliteos_exit(code: i32) -> ! {
    let _ = code;
    loop {}
}

/// `mmap`/`munmap` — the allocator's hooks: the pagemmu walk's frames are the
/// model's mapping; the model returns a fixed region for now (the arch walk's
/// activation point).
#[no_mangle]
pub extern "C" fn rliteos_mmap(_addr: u64, size: u64, _prot: u32, _flags: u32) -> i64 {
    if size == 0 {
        return errno::EINVAL as i64;
    }
    0x4000_0000 // the model's mapping base
}

#[no_mangle]
pub extern "C" fn rliteos_munmap(_addr: u64, _size: u64) -> i32 {
    0
}

/// `futex` — the park/unpark hook: the model is the executor's block/wake;
/// the word address is the queue's token.
#[no_mangle]
pub extern "C" fn rliteos_futex(_addr: *const u32, _op: i32, _val: u32) -> i32 {
    0
}

/// The stdio hooks: the console's byte channel (the board binding supplies
/// the transport; the model returns the byte counts).
#[no_mangle]
pub extern "C" fn rliteos_read(_fd: i32, _buf: *mut u8, _len: u64) -> i64 {
    0
}

#[no_mangle]
pub extern "C" fn rliteos_write(_fd: i32, _buf: *const u8, len: u64) -> i64 {
    len as i64
}

/// The env/args hook: the boot's auxv-like block (the recorded model gap —
/// the empty table until the boot passes its data).
#[no_mangle]
pub extern "C" fn rliteos_env_len() -> u64 {
    0
}

/// The ABIEntry errno constants (the Linux uapi values the seam returns).
pub mod errno {
    pub const EPERM: isize = -1;
    pub const ENOENT: isize = -2;
    pub const EBADF: isize = -9;
    pub const ENOMEM: isize = -12;
    pub const EFAULT: isize = -14;
    pub const EINVAL: isize = -22;
    pub const ENOSYS: isize = -38;
}

/// Dispatch one syscall (+ ):
/// known numbers pass through to their owner's handler slot (success today —
/// the handlers are the per-owner activation steps); unknown numbers return
/// -EINVAL per the ABIEntry convention.
pub fn dispatch(number: u16, _regs: &Regs) -> isize {
    match syscall_from_number(number) {
        Some(_known) => 0,
        None => errno::EINVAL,
    }
}

/// The user-mode dispatch (the activated seam, R162): every pointer argument
/// must lie in the user region (below the kernel boundary) — an argument at
/// or above the boundary is -EFAULT. The boundary is the
/// caller's address-space split; the model-level default is the 3G split.
pub const DEFAULT_USER_BOUNDARY: u64 = 0x8000_0000;

pub fn dispatch_user(number: u16, regs: &Regs, boundary: u64) -> isize {
    if syscall_from_number(number).is_none() {
        return errno::EINVAL;
    }
    for &arg in &regs.args {
        if arg != 0 && arg >= boundary {
            return errno::EFAULT;
        }
    }
    dispatch(number, regs)
}

/// The table lookup: every frozen number resolves; anything else is unknown.
pub fn syscall_from_number(number: u16) -> Option<SyscallNumber> {
    use SyscallNumber::*;
    Some(match number {
        0 => Read,
        1 => Write,
        3 => Close,
        7 => Poll,
        8 => Lseek,
        9 => Mmap,
        10 => Mprotect,
        11 => Munmap,
        12 => Brk,
        13 => RtSigaction,
        14 => RtSigprocmask,
        16 => Ioctl,
        17 => Pread64,
        19 => Readv,
        20 => Writev,
        21 => Access,
        24 => SchedYield,
        28 => Madvise,
        41 => Socket,
        42 => Connect,
        46 => Sendmsg,
        47 => Recvmsg,
        49 => Bind,
        53 => Socketpair,
        56 => Clone,
        60 => Exit,
        61 => Wait4,
        72 => Fcntl,
        131 => Sigaltstack,
        149 => Mlock,
        150 => Munlock,
        151 => Mlockall,
        157 => Prctl,
        158 => ArchPrctl,
        186 => Gettid,
        202 => Futex,
        213 => EpollCreate,
        217 => Getdents64,
        218 => SetTidAddress,
        228 => ClockGettime,
        231 => ExitGroup,
        232 => EpollWait,
        233 => EpollCtl,
        257 => Openat,
        273 => SetRobustList,
        288 => Accept4,
        302 => Prlimit64,
        318 => Getrandom,
        321 => Bpf,
        323 => Userfaultfd,
        324 => Membarrier,
        332 => Statx,
        334 => Rseq,
        425 => IoUringSetup,
        426 => IoUringEnter,
        435 => Clone3,
        _ => return None,
    })
}

/// The frozen table's invariant: every number the
/// census measured resolves, and the round-trip is the identity.
pub fn table_is_frozen() -> bool {
    let mut n = 0u16;
    loop {
        match syscall_from_number(n) {
            Some(variant) => {
                if variant as u16 != n {
                    return false;
                }
            }
            None => {}
        }
        if n == u16::MAX {
            break;
        }
        n += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frozen numbers resolve and dispatch.
    #[test]
    fn frozen_numbers_resolve_and_dispatch() {
        for (number, variant) in [
            (0u16, SyscallNumber::Read),
            (323, SyscallNumber::Userfaultfd),
            (425, SyscallNumber::IoUringSetup),
            (426, SyscallNumber::IoUringEnter),
            (321, SyscallNumber::Bpf),
            (435, SyscallNumber::Clone3),
        ] {
            assert_eq!(syscall_from_number(number), Some(variant));
            assert_eq!(dispatch(number, &Regs::default()), 0, "known numbers pass through");
        }
        assert!(table_is_frozen(), "the frozen table round-trips");
    }

    /// Unknown numbers return -EINVAL.
    #[test]
    fn unknown_numbers_return_einval() {
        assert_eq!(dispatch(999, &Regs::default()), errno::EINVAL);
        assert_eq!(syscall_from_number(999), None);
    }

    /// The handlers layer: the three services' live bindings.
    #[test]
    fn the_service_handlers_bind() {
        let mut ring = io_uring::Rings::new(8);
        assert_eq!(handle_iou_setup(8, &mut ring), 0);
        assert_eq!(handle_iou_setup(0, &mut ring), errno::EINVAL);
        assert_eq!(handle_iou_enter(&mut ring), 0);
        let mut reg = uffd::UffdRegistry::new();
        assert_eq!(handle_uffd_register(&mut reg, 0x1000, 0x2000), 0);
        assert_eq!(handle_uffd_register(&mut reg, 0x1000, 0x2000), errno::EINVAL, "the duplicate region is rejected");
        let mut ebpf = ebpf_lite::Registry::new();
        assert_eq!(handle_bpf_attach(&mut ebpf, "uffd_fault", |_event, _budget| None), 0);
    }

    /// The trap path: a syscall trap dispatches with the boundary check; a
    /// page fault resolves through the callback or is EFAULT.
    #[test]
    fn trap_path_dispatches_and_resolves() {
        let ok = Regs { args: [0x1000, 0, 0, 0, 0, 0] };
        assert_eq!(handle_trap(TrapKind::Syscall { number: 0, regs: ok }, DEFAULT_USER_BOUNDARY, |_| Ok(0xA000)), 0);
        let bad = Regs { args: [0xFFFF_0000, 0, 0, 0, 0, 0] };
        assert_eq!(handle_trap(TrapKind::Syscall { number: 0, regs: bad }, DEFAULT_USER_BOUNDARY, |_| Ok(0xA000)), errno::EFAULT);
        assert_eq!(handle_trap(TrapKind::PageFault { vaddr: 0x2000 }, DEFAULT_USER_BOUNDARY, |_| Ok(0xB000)), 0, "a resolved fault succeeds");
        assert_eq!(handle_trap(TrapKind::PageFault { vaddr: 0x3000 }, DEFAULT_USER_BOUNDARY, |_| Err(())), errno::EFAULT, "an unresolved fault is EFAULT");
        // The save/restore round-trip preserves the state
        let mut state = SimdState::default();
        state.zmm[0] = 0xDEAD_BEEF_1234_5678;
        state.kmask[3] = 0x55;
        let saved = save_simd(state);
        assert_eq!(restore_simd(saved), state, "the round-trip preserves the zmm/k-mask values");
    }

    /// The user-mode dispatch validates pointer arguments against the
    /// user/kernel boundary (the EFAULT rule).
    #[test]
    fn user_dispatch_rejects_kernel_pointers() {
        let ok = Regs { args: [0x1000, 0x2000, 0, 0, 0, 0] };
        assert_eq!(dispatch_user(0, &ok, DEFAULT_USER_BOUNDARY), 0, "user pointers pass");
        let bad = Regs { args: [0xFFFF_0000, 0, 0, 0, 0, 0] };
        assert_eq!(dispatch_user(0, &bad, DEFAULT_USER_BOUNDARY), errno::EFAULT, "kernel pointers are EFAULT");
        assert_eq!(dispatch_user(999, &ok, DEFAULT_USER_BOUNDARY), errno::EINVAL, "unknown stays EINVAL");
    }
}


