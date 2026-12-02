/* RISC-V QEMU virt reset vector for the rliteos boot harness.
 *
 * Sets up the stack, zeroes .bss, and calls the Rust kmain. The linker script
 * places _stack_start at the top of the initial RAM region.
 */

    .option norvc
    .section .text.init, "ax"
    .globl _start
_start:
    la   sp, _stack_start
    la   t0, _bss_start
    la   t1, _bss_end
1:  bgeu t0, t1, 2f
    sd   zero, 0(t0)
    addi t0, t0, 8
    j    1b
2:  call kmain
3:  j    3b
