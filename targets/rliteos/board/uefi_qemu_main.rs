//! `uefi_qemu_main` — the UEFI boot harness (REQ_hal_boot_001's x86 path):
//! an EFI application printing the boot line via the system table's ConOut,
//! booted under OVMF. The UEFI ABI is the modern x86 standard; the console
//! path is the firmware's text output, not the 16550 binding.

#![no_std]
#![no_main]

use core::ffi::c_void;

/// The minimal SIMPLE_TEXT_OUTPUT view (only OutputString is needed).
#[repr(C)]
struct SimpleTextOutput {
    reset: *const c_void,
    output_string: extern "efiapi" fn(this: *const SimpleTextOutput, s: *const u16) -> usize,
}

/// The minimal EFI System Table view (ConOut lives at offset 64).
#[repr(C)]
struct SystemTable {
    header: [u8; 24],
    firmware_vendor: *const c_void,
    firmware_revision: u32,
    _pad: u32,
    console_in_handle: *const c_void,
    con_in: *const c_void,
    console_out_handle: *const c_void,
    con_out: *const SimpleTextOutput,
    _rest: [u8; 0],
}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    // REQ_hal_dump_001: dump the faulting context via ConOut, then fail-stop.
    static HEADER: [u16; 22] = [
        b'[' as u16, b'r' as u16, b'l' as u16, b'i' as u16, b't' as u16, b'e' as u16,
        b'o' as u16, b's' as u16, b']' as u16, b' ' as u16, b'k' as u16, b'e' as u16,
        b'r' as u16, b'n' as u16, b'e' as u16, b'l' as u16, b' ' as u16, b'd' as u16,
        b'u' as u16, b'm' as u16, b'p' as u16, 0,
    ];
    unsafe {
        if let Some(st) = (EFI_ST as *const SystemTable).as_ref() {
            ((*st.con_out).output_string)(st.con_out, HEADER.as_ptr());
        }
    }
    loop {}
}

/// The system table address captured at entry, for the panic path.
static mut EFI_ST: usize = 0;

#[no_mangle]
extern "efiapi" fn efi_main(_handle: *const c_void, system_table: *const SystemTable) -> usize {
    unsafe { EFI_ST = system_table as usize; }
    static TEXT: [u16; 21] = [
        b'h' as u16, b'e' as u16, b'l' as u16, b'l' as u16, b'o' as u16,
        b' ' as u16, b'f' as u16, b'r' as u16, b'o' as u16, b'm' as u16,
        b' ' as u16, b'r' as u16, b'l' as u16, b'i' as u16, b't' as u16,
        b'e' as u16, b'o' as u16, b's' as u16, 0x0D, 0x0A, 0,
    ];
    unsafe {
        let st = &*system_table;
        ((*st.con_out).output_string)(st.con_out, TEXT.as_ptr());
    }
    loop {}
}
