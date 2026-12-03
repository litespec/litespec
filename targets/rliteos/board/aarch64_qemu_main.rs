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
fn panic(info: &core::panic::PanicInfo) -> ! {
    // REQ_hal_dump_001: dump the faulting context to the console, then fail-stop.
    let mut console = Pl011::new();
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
    let mut console = Pl011::new();
    console.init().ok();
    console.write_str("hello from rliteos\n").ok();
    // the panic-path smoke (REQ_hal_dump_001, the conformance test): built
    // only with --cfg panic_test, it proves the dump fires in QEMU.
    #[cfg(panic_test)]
    panic!("kernel-dump-smoke");
    #[cfg(not(panic_test))]
    loop {}
}
