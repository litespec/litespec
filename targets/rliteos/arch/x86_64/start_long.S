/* x86_64 long-mode entry for the rliteos boot harness
 * (REQ_hal_x86_boot_001's 64-bit variant): the Multiboot1 header, the 32-bit
 * entry that switches to long mode over an identity-mapped low 64M, and the
 * embedded 64-bit Rust payload (incbin'd at 0x200000).
 */

.set ALIGN,    1<<0
.set MEMINFO,  1<<1
.set FLAGS,    ALIGN | MEMINFO
.set MAGIC,    0x1BADB002
.set CHECKSUM, -(MAGIC + FLAGS)

.section .multiboot, "a"
.align 4
.long MAGIC
.long FLAGS
.long CHECKSUM

.section .bss
.align 16
stack_bottom: .skip 16384
stack_top:
.align 4096
pml4: .skip 4096
pdpt: .skip 4096
pde:  .skip 4096

.section .text
.code32
.globl _start
_start:
    cli
    mov $stack_top, %esp
    # identity-map the first 64M with 2M pages
    mov $pde, %edi
    mov $0x83, %eax
    xor %ecx, %ecx
1:  mov %eax, (%edi)
    add $0x200000, %eax
    add $8, %edi
    inc %ecx
    cmp $32, %ecx
    jne 1b
    mov $pdpt, %edi
    mov $pde, %eax
    or $0x3, %eax
    mov %eax, (%edi)
    mov $pml4, %edi
    mov $pdpt, %eax
    or $0x3, %eax
    mov %eax, (%edi)
    mov $pml4, %eax
    mov %eax, %cr3
    mov %cr4, %eax
    or $0xA0, %eax
    mov %eax, %cr4
    mov $0xC0000080, %ecx
    rdmsr
    or $0x100, %eax
    wrmsr
    mov %cr0, %eax
    or $0x80000001, %eax
    mov %eax, %cr0
    lgdt gdt64_ptr
    ljmp $0x08, $long_mode_start

.code64
long_mode_start:
    mov $0x10, %ax
    mov %ax, %ds
    mov %ax, %es
    mov %ax, %ss
    movabs $KMAIN_ADDR, %rax
    call *%rax
.hang:
    hlt
    jmp .hang

.section .x64, "a"
.incbin "build/x64_blob.bin"

.section .rodata
.align 8
gdt64:
    .quad 0
    .quad 0x00AF9A000000FFFF
    .quad 0x00AF92000000FFFF
gdt64_ptr:
    .word . - gdt64 - 1
    .long gdt64
