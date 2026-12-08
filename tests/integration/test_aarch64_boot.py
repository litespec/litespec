# tests/integration/test_aarch64_boot.py
#
# AArch64 QEMU virt live boot conformance (REQ_hal_aarch64_boot_001).

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"


@pytest.fixture(scope="module")
def aarch64_available():
    if shutil.which("qemu-system-aarch64") is None:
        pytest.skip("qemu-system-aarch64 not available")
    targets = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True).stdout
    if "aarch64-unknown-none" not in targets:
        pytest.skip("aarch64-unknown-none std not installed")
    return True


def test_aarch64_boot_artifacts_are_committed():
    doc = load_litespec(str(TARGET / "spec" / "requirements" / "hal.yaml"))
    assert any(s.id == "REQ_hal_aarch64_boot_001" for s in doc.specs)
    for rel in ("arch/aarch64/start.S", "board/aarch64-virt.ld", "board/aarch64_qemu_main.rs", "run-aarch64.sh"):
        assert (TARGET / rel).exists(), rel


def test_aarch64_qemu_boot_prints_the_boot_line(aarch64_available):
    r = subprocess.run([str(TARGET / "run-aarch64.sh")], capture_output=True, text=True, timeout=900)
    assert r.returncode == 0, r.stdout[-400:] + r.stderr[-400:]
    try:
        subprocess.run(
            [
                "qemu-system-aarch64",
                "-machine",
                "virt",
                "-cpu",
                "cortex-a53",
                "-m",
                "128M",
                "-nographic",
                "-kernel",
                str(TARGET / "build" / "rliteos-aarch64.elf"),
            ],
            capture_output=True,
            text=True,
            timeout=20,
        )
        booted = ""
    except subprocess.TimeoutExpired as exc:
        # the harness halts in an idle loop after the boot line — the timeout
        # is the expected terminal state; the output so far is the evidence.
        booted = (exc.stdout or b"").decode(errors="replace") + (exc.stderr or b"").decode(errors="replace")
    assert "hello from rliteos" in booted, booted[-200:]


def test_aarch64_image_carries_the_arm64_header():
    # REQ_hal_boot_001: the "ARM\x64" magic at the LOADED image's offset 0x38
    # (the first PT_LOAD segment, vaddr BASE) — U-Boot booti-compatible.
    import struct

    image_path = TARGET / "build" / "rliteos-aarch64.elf"
    if not image_path.exists():
        pytest.skip("the aarch64 image is not built in this environment")
    image = image_path.read_bytes()
    phoff, phnum = struct.unpack_from("<QH", image, 0x20)
    for i in range(phnum):
        ph = image[phoff + i * 56 : phoff + (i + 1) * 56]
        p_type, p_flags, p_offset, _p_vaddr = struct.unpack_from("<IIQQ", ph, 0)
        if p_type == 1 and p_flags & 4:  # PT_LOAD, executable
            assert image[p_offset + 0x38 : p_offset + 0x3C] == b"ARM\x64"
            return
    pytest.fail("no executable PT_LOAD segment found")


def test_aarch64_kernel_dump_fires_on_panic(aarch64_available):
    # REQ_hal_dump_001: a panic dumps the faulting context before fail-stop.
    import shutil

    if shutil.which("qemu-system-aarch64") is None:
        pytest.skip("qemu-system-aarch64 not available")
    build = TARGET / "build"
    # the rlibs come from the reproducible chain (idempotent)
    subprocess.run([str(TARGET / "run-aarch64.sh")], capture_output=True, text=True, timeout=900, check=True)
    rustc = [
        "rustc",
        "--edition",
        "2021",
        "--target",
        "aarch64-unknown-none",
        "--crate-type",
        "staticlib",
        "-D",
        "warnings",
        "--cfg",
        "panic_test",
        "-L",
        f"dependency={build}",
        "--extern",
        f"hal_core={build}/libhal_core_a64.rlib",
        "--extern",
        f"hal_arch_arm={build}/libhal_arch_arm.rlib",
        str(TARGET / "board" / "aarch64_qemu_main.rs"),
        "-o",
        str(build / "liba64_panic.a"),
    ]
    r = subprocess.run(rustc, capture_output=True, text=True, timeout=300)
    assert r.returncode == 0, r.stderr[-400:]
    rust_lld = "/Users/user/Documents/deepseek-harness/default-workspace/litespec/.litetools/rustup/toolchains/stable-aarch64-apple-darwin/lib/rustlib/aarch64-apple-darwin/bin/rust-lld"
    subprocess.run(
        [
            rust_lld,
            "-flavor",
            "gnu",
            "-m",
            "aarch64elf",
            "-T",
            str(TARGET / "board" / "aarch64-virt.ld"),
            "-o",
            str(build / "rliteos-aarch64-panic.elf"),
            str(build / "start_a64.o"),
            str(build / "liba64_panic.a"),
        ],
        capture_output=True,
        text=True,
        timeout=300,
        check=True,
    )
    try:
        subprocess.run(
            [
                "qemu-system-aarch64",
                "-machine",
                "virt",
                "-cpu",
                "cortex-a53",
                "-m",
                "128M",
                "-nographic",
                "-kernel",
                str(build / "rliteos-aarch64-panic.elf"),
            ],
            capture_output=True,
            text=True,
            timeout=20,
        )
        dumped = ""
    except subprocess.TimeoutExpired as exc:
        dumped = (exc.stdout or b"").decode(errors="replace") + (exc.stderr or b"").decode(errors="replace")
    assert "[rliteos] kernel dump:" in dumped, dumped[-300:]
    assert "kernel-dump-smoke" in dumped, dumped[-300:]


def test_aarch64_seam_boot_runs_the_service_rounds(aarch64_available):
    # the plan's M3 real-system step: the seam's handlers run at boot
    r = subprocess.run([str(TARGET / "run-aarch64.sh")], capture_output=True, text=True, timeout=900)
    assert r.returncode == 0, r.stdout[-400:] + r.stderr[-400:]
    try:
        subprocess.run(
            [
                "qemu-system-aarch64",
                "-machine",
                "virt",
                "-cpu",
                "cortex-a53",
                "-m",
                "128M",
                "-nographic",
                "-kernel",
                str(TARGET / "build" / "rliteos-seam.elf"),
            ],
            capture_output=True,
            text=True,
            timeout=20,
        )
        booted = ""
    except subprocess.TimeoutExpired as exc:
        booted = (exc.stdout or b"").decode(errors="replace") + (exc.stderr or b"").decode(errors="replace")
    assert "[rliteos] seam ok" in booted, booted[-300:]
    assert "[rliteos] daemon ok" in booted, booted[-300:]
    assert "[rliteos] rounds ok" in booted, booted[-300:]
