//! `aarch64_seam_main` — the seam's boot-level smoke (M3's real-system first
//! step): the boot initializes the seam's handler state and executes the
//! three services' rounds through the dispatch, printing the result.

#![no_std]
#![no_main]

extern crate alloc;

extern crate config_core;
extern crate control_plane;
extern crate ebpf_lite;
extern crate hal_arch_arm;
extern crate hal_core;
extern crate io_uring;
extern crate syscall;
extern crate uffd;

use hal_arch_arm::uart::Pl011;
use hal_core::blocking::ConsoleBlocking;
use hal_core::console::Console;

/// The boot-time bump allocator (the seam's alloc crate needs one; the boot
/// harness has no heap manager).
struct BumpAlloc;

unsafe impl core::alloc::GlobalAlloc for BumpAlloc {
    unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
        static mut HEAP: [u8; 64 * 1024] = [0; 64 * 1024];
        static mut USED: usize = 0;
        let base = core::ptr::addr_of!(HEAP) as usize;
        let start = base + USED;
        let aligned = (start + layout.align() - 1) & !(layout.align() - 1);
        let end = aligned + layout.size();
        const HEAP_LEN: usize = 64 * 1024;
        if end > base + HEAP_LEN {
            return core::ptr::null_mut();
        }
        USED = end - base;
        aligned as *mut u8
    }

    unsafe fn dealloc(&self, _ptr: *mut u8, _layout: core::alloc::Layout) {}
}

#[global_allocator]
static ALLOCATOR: BumpAlloc = BumpAlloc;

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    let mut console = Pl011::new();
    console.init().ok();
    console.write_str("[rliteos] kernel dump: ").ok();
    if let Some(msg) = info.message().as_str() {
        console.write_str(msg).ok();
    }
    console.write_str("\n").ok();
    loop {}
}

#[no_mangle]
pub extern "C" fn kmain() -> ! {
    let mut console = Pl011::new();
    console.init().ok();
    console.write_str("hello from rliteos\n").ok();

    // the seam's round: the three services' live bindings at boot
    let mut ring = io_uring::Rings::new(8);
    let setup = syscall::handle_iou_setup(8, &mut ring);
    let entered = syscall::handle_iou_enter(&mut ring);
    let mut registry = uffd::UffdRegistry::new();
    let registered = syscall::handle_uffd_register(&mut registry, 0x1000, 0x2000);
    let mut ebpf = ebpf_lite::Registry::new();
    let attached = syscall::handle_bpf_attach(&mut ebpf, "uffd_fault", |_event, _budget| None);
    if setup == 0 && entered == 0 && registered == 0 && attached == 0 {
        console.write_str("[rliteos] seam ok\n").ok();
    } else {
        console.write_str("[rliteos] seam failed\n").ok();
    }

    // the daemon's control plane at boot (M3): the probe sequence served
    let mut daemon_config = config_core::Config::defaults();
    config_core::apply(&mut daemon_config, "[klnk]\nstaging_num_pages = 32\n");
    let mut cp = control_plane::ControlPlane::new();
    let registered_region = cp.region_register(4242, 0x7fff_3000_0000, 2 * 1024 * 1024);
    let dup_rejected = !cp.region_register(4242, 0x7fff_3000_0000, 2 * 1024 * 1024);
    let locked = cp.lock_acquire(4242);
    let released = cp.lock_release(4242);
    let deregistered = cp.region_deregister(4242, 0x7fff_3000_0000);
    if daemon_config.staging_num_pages == 32 && registered_region && dup_rejected && locked && released && deregistered {
        console.write_str("[rliteos] daemon ok\n").ok();
    } else {
        console.write_str("[rliteos] daemon failed\n").ok();
    }

    // the fault round at boot: the UFFD batch + the stride publication
    let mut queue = uffd::FaultQueue::new();
    for addr in [0x1u64, 0x2, 0x3] {
        queue.enqueue(addr);
    }
    let drained: alloc::vec::Vec<u32> = queue.drain().into_iter().map(|a| a as u32).collect();
    let stride = ebpf_lite::stride_report(&drained);
    // the io_uring→block-bridge round at boot
    let mut ring2 = io_uring::Rings::new(8);
    let seq = ring2.submit(io_uring::Op::Nop).unwrap();
    ring2.complete(seq, 0);
    let drained_iou = ring2.drain().len();
    if stride == 3 && drained_iou == 1 {
        console.write_str("[rliteos] rounds ok\n").ok();
    } else {
        console.write_str("[rliteos] rounds failed\n").ok();
    }
    loop {}
}
