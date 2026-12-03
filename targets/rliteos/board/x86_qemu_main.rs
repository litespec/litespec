//! `x86_qemu_main` — the x86_64 QEMU boot harness (REQ_hal_x86_boot_001).
//!
//! The Multiboot entry (arch/x86_64/start.S) switches to long mode and calls
//! kmain; the 16550 port-I/O binding (COM1 0x3F8) prints the boot line.

#![no_std]
#![no_main]

extern crate hal_arch_x86;
extern crate hal_core;

use hal_arch_x86::uart::Uart16550;
use hal_core::blocking::ConsoleBlocking;
use hal_core::console::Console;
use hal_core::io::PortIoOp;

/// The real `in`/`out` port provider (the platform blob's unsafe core).
struct X86Ports;

impl PortIoOp for X86Ports {
    fn inb(&self, port: u16) -> u8 {
        let value: u8;
        unsafe {
            core::arch::asm!("in al, dx", in("dx") port, out("al") value, options(nomem, nostack));
        }
        value
    }

    fn outb(&mut self, port: u16, value: u8) {
        unsafe {
            core::arch::asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack));
        }
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    // REQ_hal_dump_001: dump the faulting context to the console, then fail-stop.
    let mut console = Uart16550::new(X86Ports);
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

/// The i686 core crate still emits a DWARF reference to the personality even
/// with panic=abort; provide the stub.
#[no_mangle]
pub extern "C" fn rust_eh_personality() {}

#[no_mangle]
pub extern "C" fn kmain() -> ! {
    let mut console = Uart16550::new(X86Ports);
    console.init().ok();
    console.write_str("hello from rliteos\n").ok();
    loop {}
}
