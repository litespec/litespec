# tests/integration/test_uefi_boot.py
#
# UEFI (OVMF) live boot conformance (REQ_hal_uefi_boot_001).

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
OVMF = Path("/opt/homebrew/Cellar/qemu/11.1.3/share/qemu/edk2-x86_64-code.fd")


@pytest.fixture(scope="module")
def uefi_available():
    if shutil.which("qemu-system-x86_64") is None or not OVMF.exists():
        pytest.skip("qemu-system-x86_64 or OVMF not available")
    targets = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True).stdout
    if "x86_64-unknown-uefi" not in targets:
        pytest.skip("x86_64-unknown-uefi std not installed")
    return True


def test_uefi_boot_artifacts_are_committed():
    doc = load_litespec(str(TARGET / "spec" / "requirements" / "hal.yaml"))
    assert any(s.id == "REQ_hal_uefi_boot_001" for s in doc.specs)
    for rel in ("board/uefi_qemu_main.rs", "run-uefi.sh"):
        assert (TARGET / rel).exists(), rel


def test_uefi_boot_prints_the_boot_line(uefi_available):
    r = subprocess.run([str(TARGET / "run-uefi.sh")], capture_output=True, text=True, timeout=900)
    assert r.returncode == 0, r.stdout[-400:] + r.stderr[-400:]
    try:
        subprocess.run(
            [
                "qemu-system-x86_64",
                "-nographic",
                "-drive",
                f"if=pflash,format=raw,readonly=on,file={OVMF}",
                "-drive",
                f"file=fat:rw:{TARGET / 'build' / 'uefi_fat'},format=raw",
            ],
            capture_output=True,
            text=True,
            timeout=25,
        )
        booted = ""
    except subprocess.TimeoutExpired as exc:
        booted = (exc.stdout or b"").decode(errors="replace") + (exc.stderr or b"").decode(errors="replace")
    assert "hello from rliteos" in booted, booted[-200:]
