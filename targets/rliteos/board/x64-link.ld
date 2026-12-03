OUTPUT_FORMAT(elf64-x86-64)
ENTRY(kmain)
BASE = 0x200000;
SECTIONS {
    . = BASE;
    .text : { *(.text .text.*) }
    .rodata ALIGN(4K) : { *(.rodata .rodata.*) }
    .data ALIGN(4K) : { *(.data .data.*) }
    .bss ALIGN(4K) : { *(.bss .bss.*) }
}
