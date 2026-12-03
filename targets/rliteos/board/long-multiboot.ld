OUTPUT_FORMAT(elf32-i386)
ENTRY(_start)
KERNEL_BASE = 0x100000;
SECTIONS {
    . = KERNEL_BASE;
    .text : {
        KEEP(*(.multiboot))
        *(.text .text.*)
    }
    .rodata ALIGN(4K) : { *(.rodata .rodata.*) }
    .data   ALIGN(4K) : { *(.data .data.*) }
    .bss    ALIGN(4K) : { *(.bss .bss.*) }
    . = 0x200000;
    .x64 : { KEEP(*(.x64)) }
}
