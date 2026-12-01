# tests/integration/test_io_uring.py
#
# io_uring ring core conformance (requirements/io_uring.yaml, Phase V3).

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.hoare import derive_hoare_decomposition
from litespec.lir.parser import parse_effect
from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
IOU = TARGET / "io_uring"
IOU_SPEC = TARGET / "spec" / "requirements" / "io_uring.yaml"
IOU_LIR = TARGET / "spec" / "requirements" / "lir" / "io_uring"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_io_uring_crate_compiles():
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_io_uring",
        "-D",
        "warnings",
        str(IOU / "src" / "lib.rs"),
        "-o",
        "/tmp/libiou_test.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]


def test_io_uring_contract_suite_passes():
    r = _rustc("--test", "-D", "warnings", str(IOU / "src" / "lib.rs"), "-o", "/tmp/iou_tests")
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/iou_tests"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout
    assert "test result: ok. 4 passed" in run.stdout


def test_io_uring_seam_stays_dormant():
    # REQ_iou_prereq_001: the syscall entry and async dispatch are dormant.
    doc = load_litespec(str(IOU_SPEC))
    for spec in doc.specs:
        assert spec.syscall_mapping is None and spec.ipc is None, spec.id
    assert any(s.id == "REQ_iou_status_001" for s in doc.specs)


def test_requirement_lir_is_load_bearing_for_io_uring():
    doc = load_litespec(str(IOU_SPEC))
    source = "\n".join(p.read_text() for p in sorted((IOU / "src").glob("*.rs")))
    for spec in doc.specs:
        state_machine = spec.state_machine
        if state_machine is None or not state_machine.actions:
            continue
        for action in state_machine.actions:
            if action.effect.strip() in ("", "skip"):
                continue
            effect = parse_effect(action.effect)
            result = derive_hoare_decomposition(effect, spec.id)
            assert result.sub_parts, f"{spec.id}: no decomposition"
            assert (IOU_LIR / f"{spec.id}.lir").exists(), f"{spec.id}: LIR artifact missing"
            for state_var in state_machine.state_variables:
                assert state_var.name in source, (
                    f"{spec.id}: identifier {state_var.name} missing from the implementation"
                )
                assert state_var.name in action.effect, f"{spec.id}: identifier {state_var.name} missing from its LIR"


def test_io_uring_compiles_for_armv7a_none_eabi_if_std_present():
    targets = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True).stdout
    if "armv7a-none-eabi" not in targets:
        pytest.skip("armv7a-none-eabi std not installed")
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_io_uring",
        "-D",
        "warnings",
        "--target",
        "armv7a-none-eabi",
        str(IOU / "src" / "lib.rs"),
        "-o",
        "/tmp/libiou_arm.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]
