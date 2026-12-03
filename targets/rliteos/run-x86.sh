#!/usr/bin/env bash
# x86 Multiboot live boot (REQ_hal_x86_boot_001): the 32-bit multiboot entry
# + the 16550 port-I/O binding print the boot line under qemu-system-x86_64.
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BUILD="$DIR/build"
mkdir -p "$BUILD"

CC="${CC:-/opt/homebrew/opt/llvm/bin/clang}"
RUST_LD="${RUST_LD:-/Users/user/Documents/deepseek-harness/default-workspace/litespec/.litetools/rustup/toolchains/stable-aarch64-apple-darwin/lib/rustlib/aarch64-apple-darwin/bin/rust-lld}"
TRIPLE="i686-unknown-linux-gnu"

rustc --edition 2021 --target "$TRIPLE" --crate-type lib --crate-name hal_core -D warnings -C panic=abort \
    "$DIR/hal-core/src/lib.rs" -o "$BUILD/libhal_core_x86.rlib"
rustc --edition 2021 --target "$TRIPLE" --crate-type lib --crate-name hal_arch_x86 -D warnings -C panic=abort \
    -L "dependency=$BUILD" --extern "hal_core=$BUILD/libhal_core_x86.rlib" \
    "$DIR/hal-arch-x86/src/lib.rs" -o "$BUILD/libhal_arch_x86.rlib"
rustc --edition 2021 --target "$TRIPLE" --crate-type staticlib -D warnings -C panic=abort \
    -L "dependency=$BUILD" \
    --extern "hal_core=$BUILD/libhal_core_x86.rlib" \
    --extern "hal_arch_x86=$BUILD/libhal_arch_x86.rlib" \
    "$DIR/board/x86_qemu_main.rs" -o "$BUILD/libx86_main.a"
"$CC" --target=i386-unknown-none -c "$DIR/arch/x86_64/start.S" -o "$BUILD/start_x86.o"
"$RUST_LD" -flavor gnu -m elf_i386 -T "$DIR/board/x86-multiboot.ld" \
    -o "$BUILD/rliteos-x86.elf" "$BUILD/start_x86.o" "$BUILD/libx86_main.a"
echo "built build/rliteos-x86.elf"

# ---- the 64-bit long-mode variant (REQ_hal_x86_boot_002) ----
X64_CB="/Users/user/Documents/deepseek-harness/default-workspace/litespec/.litetools/rustup/toolchains/stable-aarch64-apple-darwin/lib/rustlib/x86_64-unknown-none/lib/libcompiler_builtins-84c3bd737bdce2e2.rlib"
OBJCOPY="${OBJCOPY:-/opt/homebrew/opt/llvm/bin/llvm-objcopy}"
build_x64() {
    rustc --edition 2021 --target x86_64-unknown-none --crate-type lib --crate-name hal_core -D warnings \
        "$DIR/hal-core/src/lib.rs" -o "$BUILD/libhal_core_x64.rlib"
    rustc --edition 2021 --target x86_64-unknown-none --crate-type lib --crate-name hal_arch_x86 -D warnings \
        -L "dependency=$BUILD" --extern "hal_core=$BUILD/libhal_core_x64.rlib" \
        "$DIR/hal-arch-x86/src/lib.rs" -o "$BUILD/libhal_arch_x86_x64.rlib"
    rustc --edition 2021 --target x86_64-unknown-none --crate-type staticlib -D warnings -C panic=abort \
        -L "dependency=$BUILD" \
        --extern "hal_core=$BUILD/libhal_core_x64.rlib" \
        --extern "hal_arch_x86=$BUILD/libhal_arch_x86_x64.rlib" \
        "$DIR/board/x86_qemu_main.rs" -o "$BUILD/libx64_main.a"
    "$RUST_LD" -flavor gnu -m elf_x86_64 -T "$DIR/board/x64-link.ld" \
        -o "$BUILD/x64_payload.elf" "$BUILD/libx64_main.a" "$X64_CB"
    "$OBJCOPY" -O binary "$BUILD/x64_payload.elf" "$BUILD/x64_blob.bin"
    KMAIN_ADDR="$("${NM:-/opt/homebrew/opt/llvm/bin/llvm-nm}" "$BUILD/x64_payload.elf" | awk '$3 == "kmain" { print $1 }')"
    sed "s/KMAIN_ADDR/0x$KMAIN_ADDR/" "$DIR/arch/x86_64/start_long.S" > "$BUILD/start_long_patched.S"
    "$CC" --target=i386-unknown-none -I "$DIR" -c "$BUILD/start_long_patched.S" -o "$BUILD/start_long.o"
    "$RUST_LD" -flavor gnu -m elf_i386 -T "$DIR/board/long-multiboot.ld" \
        -o "$BUILD/rliteos-x64.elf" "$BUILD/start_long.o"
    echo "built build/rliteos-x64.elf"
}
build_x64
