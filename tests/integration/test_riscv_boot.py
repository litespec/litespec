# tests/integration/test_riscv_boot.py
#
# RISC-V QEMU virt live boot conformance (REQ_hal_riscv_boot_001).

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"


@pytest.fixture(scope="module")
def riscv_available():
    if shutil.which("qemu-system-riscv64") is None:
        pytest.skip("qemu-system-riscv64 not available")
    targets = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True).stdout
    if "riscv64gc-unknown-none-elf" not in targets:
        pytest.skip("riscv64gc-unknown-none-elf std not installed")
    return True


def test_riscv_boot_artifacts_are_committed():
    doc = load_litespec(str(TARGET / "spec" / "requirements" / "hal.yaml"))
    assert any(s.id == "REQ_hal_riscv_boot_001" for s in doc.specs)
    for rel in ("arch/riscv64/start.S", "board/riscv-virt.ld", "board/riscv_qemu_main.rs", "run-riscv.sh"):
        assert (TARGET / rel).exists(), rel


def test_riscv_qemu_boot_prints_the_boot_line(riscv_available):
    r = subprocess.run([str(TARGET / "run-riscv.sh")], capture_output=True, text=True, timeout=900)
    assert r.returncode == 0, r.stdout[-400:] + r.stderr[-400:]
    try:
        subprocess.run(
            [
                "qemu-system-riscv64",
                "-machine",
                "virt",
                "-nographic",
                "-kernel",
                str(TARGET / "build" / "rliteos-riscv.elf"),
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


def test_riscv_kernel_dump_fires_on_panic(riscv_available):
    # REQ_hal_dump_001: a panic dumps the faulting context before fail-stop.
    build = TARGET / "build"
    subprocess.run([str(TARGET / "run-riscv.sh")], capture_output=True, text=True, timeout=900, check=True)
    r = subprocess.run(
        [
            "rustc",
            "--edition",
            "2021",
            "--target",
            "riscv64gc-unknown-none-elf",
            "--crate-type",
            "staticlib",
            "-D",
            "warnings",
            "--cfg",
            "panic_test",
            "-L",
            f"dependency={build}",
            "--extern",
            f"hal_core={build}/libhal_core.rlib",
            "--extern",
            f"hal_arch_riscv={build}/libhal_arch_riscv.rlib",
            str(TARGET / "board" / "riscv_qemu_main.rs"),
            "-o",
            str(build / "libriscv_panic.a"),
        ],
        capture_output=True,
        text=True,
        timeout=300,
    )
    assert r.returncode == 0, r.stderr[-400:]
    rust_lld = "/Users/user/Documents/deepseek-harness/default-workspace/litespec/.litetools/rustup/toolchains/stable-aarch64-apple-darwin/lib/rustlib/aarch64-apple-darwin/bin/rust-lld"
    subprocess.run(
        [
            rust_lld,
            "-flavor",
            "gnu",
            "-m",
            "elf64lriscv",
            "-T",
            str(TARGET / "board" / "riscv-virt.ld"),
            "-o",
            str(build / "rliteos-riscv-panic.elf"),
            str(build / "start.o"),
            str(build / "libriscv_panic.a"),
        ],
        capture_output=True,
        text=True,
        timeout=300,
        check=True,
    )
    try:
        subprocess.run(
            [
                "qemu-system-riscv64",
                "-machine",
                "virt",
                "-nographic",
                "-kernel",
                str(build / "rliteos-riscv-panic.elf"),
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
