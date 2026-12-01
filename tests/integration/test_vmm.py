# tests/integration/test_vmm.py
#
# VMM kernel-side core conformance (requirements/vmm.yaml, Phase V1).

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.hoare import derive_hoare_decomposition
from litespec.lir.parser import parse_effect
from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
VMM = TARGET / "vmm"
VMM_SPEC = TARGET / "spec" / "requirements" / "vmm.yaml"
VMM_LIR = TARGET / "spec" / "requirements" / "lir" / "vmm"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_vmm_crate_compiles():
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_vmm",
        "-D",
        "warnings",
        str(VMM / "src" / "lib.rs"),
        "-o",
        "/tmp/libvmm_test.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]


def test_vmm_contract_suite_passes():
    r = _rustc("--test", "-D", "warnings", str(VMM / "src" / "lib.rs"), "-o", "/tmp/vmm_tests")
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/vmm_tests"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout
    assert "test result: ok. 5 passed" in run.stdout


def test_vmm_activation_stays_dormant():
    # REQ_vmm_status_001 / REQ_vmm_prereq_001: per-process activation and the
    # syscall seam are dormant; the HAL page-level contract is recorded.
    doc = load_litespec(str(VMM_SPEC))
    for spec in doc.specs:
        assert spec.syscall_mapping is None and spec.ipc is None, spec.id
    hal = load_litespec(str(TARGET / "spec" / "requirements" / "hal.yaml"))
    assert any(s.id == "REQ_hal_pagemmu_001" for s in hal.specs)


def test_requirement_lir_is_load_bearing_for_vmm():
    doc = load_litespec(str(VMM_SPEC))
    source = "\n".join(p.read_text() for p in sorted((VMM / "src").glob("*.rs")))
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
            assert (VMM_LIR / f"{spec.id}.lir").exists(), f"{spec.id}: LIR artifact missing"
            for state_var in state_machine.state_variables:
                assert state_var.name in source, (
                    f"{spec.id}: identifier {state_var.name} missing from the implementation"
                )
                assert state_var.name in action.effect, f"{spec.id}: identifier {state_var.name} missing from its LIR"


def test_vmm_compiles_for_armv7a_none_eabi_if_std_present():
    targets = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True).stdout
    if "armv7a-none-eabi" not in targets:
        pytest.skip("armv7a-none-eabi std not installed")
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_vmm",
        "-D",
        "warnings",
        "--target",
        "armv7a-none-eabi",
        str(VMM / "src" / "lib.rs"),
        "-o",
        "/tmp/libvmm_arm.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]
