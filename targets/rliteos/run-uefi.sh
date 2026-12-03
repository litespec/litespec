#!/usr/bin/env bash
# UEFI (OVMF) live boot (REQ_hal_uefi_boot_001): the EFI application prints
# the boot line via the firmware's ConOut under qemu-system-x86_64.
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BUILD="$DIR/build"
mkdir -p "$BUILD/uefi_fat/EFI/BOOT"

OVMF="${OVMF:-/opt/homebrew/Cellar/qemu/11.1.3/share/qemu/edk2-x86_64-code.fd}"

rustc --edition 2021 --target x86_64-unknown-uefi -D warnings -C panic=abort \
    "$DIR/board/uefi_qemu_main.rs" -o "$BUILD/uefi_fat/EFI/BOOT/BOOTX64.EFI"
echo "built build/uefi_fat/EFI/BOOT/BOOTX64.EFI"
