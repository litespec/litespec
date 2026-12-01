# tests/integration/test_ebpf_lite.py
#
# eBPF-lite probe registry conformance (requirements/ebpf_lite.yaml, Phase V4).

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
EBPF = TARGET / "ebpf_lite"
EBPF_SPEC = TARGET / "spec" / "requirements" / "ebpf_lite.yaml"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_ebpf_lite_crate_compiles():
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_ebpf_lite",
        "-D",
        "warnings",
        str(EBPF / "src" / "lib.rs"),
        "-o",
        "/tmp/libebpf_test.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]


def test_ebpf_lite_contract_suite_passes():
    r = _rustc("--test", "-D", "warnings", str(EBPF / "src" / "lib.rs"), "-o", "/tmp/ebpf_tests")
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/ebpf_tests"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout
    assert "test result: ok. 5 passed" in run.stdout


def test_ebpf_engine_stays_dormant():
    # REQ_ebpf_prereq_001: the bytecode engine and verifier are dormant.
    doc = load_litespec(str(EBPF_SPEC))
    for spec in doc.specs:
        assert spec.syscall_mapping is None and spec.ipc is None, spec.id
    assert any(s.id == "REQ_ebpf_status_001" for s in doc.specs)


def test_ebpf_lite_compiles_for_armv7a_none_eabi_if_std_present():
    targets = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True).stdout
    if "armv7a-none-eabi" not in targets:
        pytest.skip("armv7a-none-eabi std not installed")
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_ebpf_lite",
        "-D",
        "warnings",
        "--target",
        "armv7a-none-eabi",
        str(EBPF / "src" / "lib.rs"),
        "-o",
        "/tmp/libebpf_arm.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]
