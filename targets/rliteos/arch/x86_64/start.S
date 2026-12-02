/* x86 Multiboot1 entry for the rliteos boot harness (REQ_hal_x86_boot_001).
 *
 * QEMU's -kernel protocol: the Multiboot header at the top of the image and
 * a 32-bit entry (EAX carries the Multiboot magic), a stack, and the Rust
 * kmain. The port-I/O console binding runs identically in 32-bit mode.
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
stack_bottom:
.skip 16384
stack_top:

.section .text
.code32
.globl _start
_start:
    cli
    mov $stack_top, %esp
    call kmain
.hang:
    hlt
    jmp .hang

/* compiler-rt builtins the i686 core crate expects (no libc in the image). */
.globl memcpy
memcpy:
    mov 4(%esp), %edi
    mov 8(%esp), %esi
    mov 12(%esp), %ecx
    rep movsb
    mov 4(%esp), %eax
    ret

.globl memcmp
memcmp:
    mov 4(%esp), %esi
    mov 8(%esp), %edi
    mov 12(%esp), %ecx
    xor %eax, %eax
    repe cmpsb
    je 1f
    mov $-1, %eax
    ja 1f
    mov $1, %eax
1:  ret

.globl memmove
memmove:
    mov 4(%esp), %edi
    mov 8(%esp), %esi
    mov 12(%esp), %ecx
    cmp %esi, %edi
    jbe 2f
    lea -1(%esi,%ecx), %esi
    lea -1(%edi,%ecx), %edi
    std
2:  rep movsb
    cld
    mov 4(%esp), %eax
    ret

.globl bcmp
bcmp:
    mov 4(%esp), %esi
    mov 8(%esp), %edi
    mov 12(%esp), %ecx
    xor %eax, %eax
    repe cmpsb
    jne 1f
    ret
1:  mov $1, %eax
    ret

.globl memset
memset:
    mov 4(%esp), %edi
    mov 12(%esp), %ecx
    mov 8(%esp), %eax
    rep stosb
    mov 4(%esp), %eax
    ret
