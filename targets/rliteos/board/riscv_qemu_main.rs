//! `riscv_qemu_main` — the RISC-V QEMU `virt` boot harness.
//!
//! REQ_hal_riscv_boot_001: the reset vector (arch/riscv64/start.S) zeroes
//! .bss, enters kmain, the SiFive console binding prints the boot line, and
//! the machine halts. This is the RISC-V twin of the ARM smoke boot.

#![no_std]
#![no_main]

extern crate hal_arch_riscv;
extern crate hal_core;

use hal_arch_riscv::uart::SifiveUart;
use hal_core::blocking::ConsoleBlocking;
use hal_core::console::Console;

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {}
}

#[no_mangle]
pub extern "C" fn kmain() -> ! {
    let mut console = SifiveUart::new();
    console.init().ok();
    console.write_str("hello from rliteos\n").ok();
    loop {}
}
