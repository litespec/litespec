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
fn panic(info: &core::panic::PanicInfo) -> ! {
    // REQ_hal_dump_001: dump the faulting context to the console, then fail-stop.
    let mut console = SifiveUart::new();
    console.init().ok();
    console.write_str("[rliteos] kernel dump: ").ok();
    if let Some(msg) = info.message().as_str() {
        console.write_str(msg).ok();
    }
    if let Some(loc) = info.location() {
        let mut buf = [0u8; 32];
        let line = format_line(loc.line(), &mut buf);
        console.write_str(" @ ").ok();
        console.write_str(loc.file()).ok();
        console.write_str(":").ok();
        console.write_str(line).ok();
    }
    console.write_str("\n").ok();
    loop {}
}

fn format_line<'a>(line: u32, buf: &'a mut [u8; 32]) -> &'a str {
    let mut i = buf.len();
    let mut v = line;
    loop {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    core::str::from_utf8(&buf[i..]).unwrap()
}

#[no_mangle]
pub extern "C" fn kmain() -> ! {
    let mut console = SifiveUart::new();
    console.init().ok();
    console.write_str("hello from rliteos\n").ok();
    // the panic-path smoke (REQ_hal_dump_001, the conformance test)
    #[cfg(panic_test)]
    panic!("kernel-dump-smoke");
    #[cfg(not(panic_test))]
    loop {}
}
