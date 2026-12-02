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
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {}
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
