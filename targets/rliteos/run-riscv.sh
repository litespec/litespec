#!/usr/bin/env bash
# RISC-V QEMU virt live boot (REQ_hal_riscv_boot_001): the reset vector +
# the SiFive console binding print the boot line under qemu-system-riscv64.
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BUILD="$DIR/build"
mkdir -p "$BUILD"

CC="${CC:-/opt/homebrew/opt/llvm/bin/clang}"
RUST_LD="${RUST_LD:-/Users/user/Documents/deepseek-harness/default-workspace/litespec/.litetools/rustup/toolchains/stable-aarch64-apple-darwin/lib/rustlib/aarch64-apple-darwin/bin/rust-lld}"
TRIPLE="riscv64gc-unknown-none-elf"

rustc --edition 2021 --target "$TRIPLE" --crate-type lib --crate-name hal_core -D warnings \
    "$DIR/hal-core/src/lib.rs" -o "$BUILD/libhal_core.rlib"
rustc --edition 2021 --target "$TRIPLE" --crate-type lib --crate-name hal_arch_riscv -D warnings \
    -L "dependency=$BUILD" --extern "hal_core=$BUILD/libhal_core.rlib" \
    "$DIR/hal-arch-riscv/src/lib.rs" -o "$BUILD/libhal_arch_riscv.rlib"
rustc --edition 2021 --target "$TRIPLE" --crate-type staticlib -D warnings \
    -L "dependency=$BUILD" \
    --extern "hal_core=$BUILD/libhal_core.rlib" \
    --extern "hal_arch_riscv=$BUILD/libhal_arch_riscv.rlib" \
    "$DIR/board/riscv_qemu_main.rs" -o "$BUILD/libriscv_main.a"
"$CC" --target=riscv64-unknown-none -march=rv64gc -mabi=lp64d -c "$DIR/arch/riscv64/start.S" -o "$BUILD/start.o"
"$RUST_LD" -flavor gnu -m elf64lriscv -T "$DIR/board/riscv-virt.ld" \
    -o "$BUILD/rliteos-riscv.elf" "$BUILD/start.o" "$BUILD/libriscv_main.a"
echo "built build/rliteos-riscv.elf"
