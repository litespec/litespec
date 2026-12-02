OUTPUT_ARCH(riscv)
ENTRY(_start)
BASE_ADDRESS = 0x80000000;

SECTIONS {
    . = BASE_ADDRESS;
    .text : {
        KEEP(*(.text.init))
        *(.text .text.*)
    }
    .rodata ALIGN(4K) : { *(.rodata .rodata.*) }
    .data   ALIGN(4K) : { *(.data .data.*) }
    .bss    ALIGN(4K) : {
        _bss_start = .;
        *(.bss .bss.*)
        _bss_end = .;
    }
    _stack_start = BASE_ADDRESS + 128M;
}
