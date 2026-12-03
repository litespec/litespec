/* AArch64 QEMU virt reset vector for the rliteos boot harness
 * (REQ_hal_aarch64_boot_001). QEMU enters at EL1; the vector sets up the
 * stack, zeroes .bss, and calls the Rust kmain.
 */

    /* The 64-byte arm64 Linux image header (REQ_hal_boot_001): makes the
     * image loadable by U-Boot's booti AND by QEMU's -kernel. Word 0 branches
     * to the entry; the magic "ARM\x64" sits at offset 0x38.
     */
    .section .head.text, "ax"
    b _start
    .long 0                         // offset 4: reserved
    .quad 0                         // offset 8: text_offset
    .quad 0                         // offset 16: image_size (0 = unknown)
    .quad 0x2                       // offset 24: flags (LE + 4K pages)
    .quad 0                         // offset 32: reserved
    .quad 0                         // offset 40: reserved
    .quad 0                         // offset 48: reserved
    .byte 0x41, 0x52, 0x4D, 0x64    // offset 56: "ARM\x64"
    .long 0                         // offset 60: pad to 64

    .section .text.init, "ax"
    .globl _start
_start:
    adrp x0, _stack_start
    add  sp, x0, :lo12:_stack_start
    adrp x1, _bss_start
    add  x1, x1, :lo12:_bss_start
    adrp x2, _bss_end
    add  x2, x2, :lo12:_bss_end
1:  cmp  x1, x2
    b.ge 2f
    str  xzr, [x1], #8
    b    1b
2:  bl   kmain
3:  wfe
    b    3b
