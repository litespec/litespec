# tests/integration/test_x86_boot.py
#
# x86 Multiboot live boot conformance (REQ_hal_x86_boot_001).

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"


@pytest.fixture(scope="module")
def x86_available():
    if shutil.which("qemu-system-x86_64") is None:
        pytest.skip("qemu-system-x86_64 not available")
    targets = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True).stdout
    if "i686-unknown-linux-gnu" not in targets:
        pytest.skip("i686-unknown-linux-gnu std not installed")
    return True


def test_x86_boot_artifacts_are_committed():
    doc = load_litespec(str(TARGET / "spec" / "requirements" / "hal.yaml"))
    assert any(s.id == "REQ_hal_x86_boot_001" for s in doc.specs)
    for rel in ("arch/x86_64/start.S", "board/x86-multiboot.ld", "board/x86_qemu_main.rs", "run-x86.sh"):
        assert (TARGET / rel).exists(), rel


def test_x86_qemu_boot_prints_the_boot_line(x86_available):
    r = subprocess.run([str(TARGET / "run-x86.sh")], capture_output=True, text=True, timeout=900)
    assert r.returncode == 0, r.stdout[-400:] + r.stderr[-400:]
    try:
        subprocess.run(
            ["qemu-system-x86_64", "-nographic", "-kernel", str(TARGET / "build" / "rliteos-x86.elf")],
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


def test_x64_long_mode_boot_prints_the_boot_line(x86_available):
    try:
        subprocess.run(
            ["qemu-system-x86_64", "-nographic", "-kernel", str(TARGET / "build" / "rliteos-x64.elf")],
            capture_output=True,
            text=True,
            timeout=20,
        )
        booted = ""
    except subprocess.TimeoutExpired as exc:
        booted = (exc.stdout or b"").decode(errors="replace") + (exc.stderr or b"").decode(errors="replace")
    assert "hello from rliteos" in booted, booted[-200:]
