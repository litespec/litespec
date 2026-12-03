//! `aarch64_qemu_main` — the AArch64 QEMU virt boot harness
//! (REQ_hal_aarch64_boot_001): the reset vector enters kmain and the PL011
//! console binding prints the boot line.

#![no_std]
#![no_main]

extern crate hal_arch_arm;
extern crate hal_core;

use hal_arch_arm::uart::Pl011;
use hal_core::blocking::ConsoleBlocking;
use hal_core::console::Console;

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {}
}

#[no_mangle]
pub extern "C" fn kmain() -> ! {
    let mut console = Pl011::new();
    console.init().ok();
    console.write_str("hello from rliteos\n").ok();
    loop {}
}
