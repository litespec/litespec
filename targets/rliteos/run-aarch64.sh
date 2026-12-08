#!/usr/bin/env bash
# AArch64 QEMU virt live boot (REQ_hal_aarch64_boot_001): the reset vector +
# the PL011 console binding print the boot line under qemu-system-aarch64.
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BUILD="$DIR/build"
mkdir -p "$BUILD"

CC="${CC:-/opt/homebrew/opt/llvm/bin/clang}"
RUST_LD="${RUST_LD:-/Users/user/Documents/deepseek-harness/default-workspace/litespec/.litetools/rustup/toolchains/stable-aarch64-apple-darwin/lib/rustlib/aarch64-apple-darwin/bin/rust-lld}"
TRIPLE="aarch64-unknown-none"

rustc --edition 2021 --target "$TRIPLE" --crate-type lib --crate-name hal_core -D warnings \
    "$DIR/hal-core/src/lib.rs" -o "$BUILD/libhal_core_a64.rlib"
rustc --edition 2021 --target "$TRIPLE" --crate-type lib --crate-name hal_arch_arm -D warnings \
    -L "dependency=$BUILD" --extern "hal_core=$BUILD/libhal_core_a64.rlib" \
    "$DIR/hal-arch-arm/src/lib.rs" -o "$BUILD/libhal_arch_arm.rlib"
rustc --edition 2021 --target "$TRIPLE" --crate-type staticlib -D warnings \
    -L "dependency=$BUILD" \
    --extern "hal_core=$BUILD/libhal_core_a64.rlib" \
    --extern "hal_arch_arm=$BUILD/libhal_arch_arm.rlib" \
    "$DIR/board/aarch64_qemu_main.rs" -o "$BUILD/liba64_main.a"
"$CC" --target=aarch64-unknown-none -c "$DIR/arch/aarch64/start.S" -o "$BUILD/start_a64.o"
"$RUST_LD" -flavor gnu -m aarch64elf -T "$DIR/board/aarch64-virt.ld" \
    -o "$BUILD/rliteos-aarch64.elf" "$BUILD/start_a64.o" "$BUILD/liba64_main.a"
echo "built build/rliteos-aarch64.elf"

# The syscall layer's rounds (the plan's M3 real-system step): the seam chain
# builds the three services' live bindings and the seam boot harness.
rustc --edition 2021 --target "$TRIPLE" --crate-type lib --crate-name rliteos_vmm -D warnings "$DIR/vmm/src/lib.rs" -o "$BUILD/librliteos_vmm.rlib"
rustc --edition 2021 --target "$TRIPLE" --crate-type lib --crate-name uffd -D warnings -L "dependency=$BUILD" --extern "rliteos_vmm=$BUILD/librliteos_vmm.rlib" "$DIR/uffd/src/lib.rs" -o "$BUILD/libuffd.rlib"
rustc --edition 2021 --target "$TRIPLE" --crate-type lib --crate-name io_uring -D warnings "$DIR/io_uring/src/lib.rs" -o "$BUILD/libio_uring.rlib"
rustc --edition 2021 --target "$TRIPLE" --crate-type lib --crate-name ebpf_lite -D warnings "$DIR/ebpf_lite/src/lib.rs" -o "$BUILD/libebpf_lite.rlib"
rustc --edition 2021 --target "$TRIPLE" --crate-type lib --crate-name config_core -D warnings "$DIR/config/core.rs" -o "$BUILD/libconfig_core.rlib"
rustc --edition 2021 --target "$TRIPLE" --crate-type lib --crate-name control_plane -D warnings "$DIR/control_plane/core.rs" -o "$BUILD/libcontrol_plane.rlib"
rustc --edition 2021 --target "$TRIPLE" --crate-type lib --crate-name syscall -D warnings -L "dependency=$BUILD" \
    --extern "io_uring=$BUILD/libio_uring.rlib" --extern "uffd=$BUILD/libuffd.rlib" --extern "ebpf_lite=$BUILD/libebpf_lite.rlib" \
    "$DIR/syscall/core.rs" -o "$BUILD/libsyscall.rlib"
rustc --edition 2021 --target "$TRIPLE" --crate-type staticlib -D warnings -L "dependency=$BUILD" \
    --extern "hal_core=$BUILD/libhal_core_a64.rlib" --extern "hal_arch_arm=$BUILD/libhal_arch_arm.rlib" \
    --extern "io_uring=$BUILD/libio_uring.rlib" --extern "uffd=$BUILD/libuffd.rlib" \
    --extern "ebpf_lite=$BUILD/libebpf_lite.rlib" --extern "syscall=$BUILD/libsyscall.rlib" \
    --extern "config_core=$BUILD/libconfig_core.rlib" --extern "control_plane=$BUILD/libcontrol_plane.rlib" \
    "$DIR/board/aarch64_seam_main.rs" -o "$BUILD/libseam_main.a"
"$RUST_LD" -flavor gnu -m aarch64elf -T "$DIR/board/aarch64-virt.ld" \
    -o "$BUILD/rliteos-seam.elf" "$BUILD/start_a64.o" "$BUILD/libseam_main.a"
echo "built build/rliteos-seam.elf"
