# tests/integration/test_kernel_mm.py
#
# kernel_mm block-pool conformance (requirements/kernel_mm.yaml).

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
KMM = TARGET / "kernel_mm"
KMM_SPEC = TARGET / "spec" / "requirements" / "kernel_mm.yaml"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_kernel_mm_crate_compiles():
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_kernel_mm",
        "-D",
        "warnings",
        str(KMM / "src" / "lib.rs"),
        "-o",
        "/tmp/libkmm_test.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]


def test_kernel_mm_contract_suite_passes():
    r = _rustc("--test", "-D", "warnings", str(KMM / "src" / "lib.rs"), "-o", "/tmp/kmm_tests")
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/kmm_tests"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout
    assert "test result: ok. 4 passed" in run.stdout


def test_kernel_mm_observables_name_the_lir_state():
    doc = load_litespec(str(KMM_SPEC))
    invariant = next(s for s in doc.specs if s.id == "REQ_mm_pool_invariant_001")
    assert any(sv.name == "free_list" for sv in invariant.state_machine.state_variables)
    source = (KMM / "src" / "lib.rs").read_text()
    assert "fn free_list(" in source and "fn free_list_ordered_by_size(" in source


def test_kernel_mm_compiles_for_armv7a_none_eabi_if_std_present():
    targets = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True).stdout
    if "armv7a-none-eabi" not in targets:
        pytest.skip("armv7a-none-eabi std not installed")
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_kernel_mm",
        "-D",
        "warnings",
        "--target",
        "armv7a-none-eabi",
        str(KMM / "src" / "lib.rs"),
        "-o",
        "/tmp/libkmm_arm.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]
