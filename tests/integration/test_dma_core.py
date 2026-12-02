# tests/integration/test_dma_core.py
#
# DMA core conformance (requirements/drivers_dma.yaml).

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
DMA = TARGET / "drivers" / "dma" / "core.rs"
DMA_SPEC = TARGET / "spec" / "requirements" / "drivers_dma.yaml"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_dma_core_compiles():
    r = _rustc(
        "--crate-type", "lib", "--crate-name", "rliteos_dma", "-D", "warnings", str(DMA), "-o", "/tmp/libdma_test.rlib"
    )
    assert r.returncode == 0, r.stderr[:800]


def test_dma_contract_suite_passes():
    r = _rustc("--test", "-D", "warnings", str(DMA), "-o", "/tmp/dma_tests")
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/dma_tests"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout
    assert "test result: ok. 3 passed" in run.stdout


def test_dma_observables_name_the_lir_state():
    doc = load_litespec(str(DMA_SPEC))
    names = {sv.name for s in doc.specs if s.state_machine for sv in s.state_machine.state_variables}
    assert "transferred" in names
    source = DMA.read_text()
    assert "fn transferred(" in source


def test_dma_compiles_for_armv7a_none_eabi_if_std_present():
    targets = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True).stdout
    if "armv7a-none-eabi" not in targets:
        pytest.skip("armv7a-none-eabi std not installed")
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_dma",
        "-D",
        "warnings",
        "--target",
        "armv7a-none-eabi",
        str(DMA),
        "-o",
        "/tmp/libdma_arm.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]
