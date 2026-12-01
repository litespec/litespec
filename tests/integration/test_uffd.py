# tests/integration/test_uffd.py
#
# UFFD kernel-side interception core conformance (requirements/userfaultfd.yaml).

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.hoare import derive_hoare_decomposition
from litespec.lir.parser import parse_effect
from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
UFFD = TARGET / "uffd"
UFFD_SPEC = TARGET / "spec" / "requirements" / "userfaultfd.yaml"
UFFD_LIR = TARGET / "spec" / "requirements" / "lir" / "userfaultfd"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def _build_vmm(target: str | None = None) -> str:
    args = ["--crate-type", "lib", "--crate-name", "rliteos_vmm", "-D", "warnings"]
    if target:
        args += ["--target", target]
    out = "/tmp/libvmm_arm_test.rlib" if target else "/tmp/libvmm_test.rlib"
    r = _rustc(*args, str(TARGET / "vmm" / "src" / "lib.rs"), "-o", out)
    assert r.returncode == 0, r.stderr[:800]
    return out


def test_uffd_crate_compiles():
    vmm_rlib = _build_vmm()
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "uffd",
        "-D",
        "warnings",
        "--extern",
        f"rliteos_vmm={vmm_rlib}",
        str(UFFD / "src" / "lib.rs"),
        "-o",
        "/tmp/libuffd_test.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]


def test_uffd_contract_suite_passes():
    vmm_rlib = _build_vmm()
    r = _rustc(
        "--test",
        "-D",
        "warnings",
        "--extern",
        f"rliteos_vmm={vmm_rlib}",
        str(UFFD / "src" / "lib.rs"),
        "-o",
        "/tmp/uffd_tests",
    )
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/uffd_tests"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout
    assert "test result: ok. 9 passed" in run.stdout


def test_uffd_seam_stays_dormant():
    # REQ_uffd_status_001 / REQ_uffd_prereq_001: the UFFDIO user seam is dormant
    doc = load_litespec(str(UFFD_SPEC))
    for spec in doc.specs:
        assert spec.syscall_mapping is None and spec.ipc is None, spec.id
    assert any(
        s.id == "REQ_uffd_status_001" and s.contract.invariants[0].expression == "uffd_absent = true" for s in doc.specs
    )


def test_requirement_lir_is_load_bearing_for_uffd():
    doc = load_litespec(str(UFFD_SPEC))
    source = "\n".join(p.read_text() for p in sorted((UFFD / "src").glob("*.rs")))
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
            assert (UFFD_LIR / f"{spec.id}.lir").exists(), f"{spec.id}: LIR artifact missing"
            if spec.id == "REQ_uffd_move_001":
                # The MOVE op belongs to the dormant UFFDIO seam (REQ_uffd_status_001):
                # the LIR is load-bearing spec-side, but no implementation exists yet.
                assert "moved_pages" in action.effect, f"{spec.id}: identifier moved_pages missing from its LIR"
                continue
            for state_var in state_machine.state_variables:
                assert state_var.name in source, (
                    f"{spec.id}: identifier {state_var.name} missing from the implementation"
                )
                assert state_var.name in action.effect, f"{spec.id}: identifier {state_var.name} missing from its LIR"
            assert "fault_queue" in source, "REQ_uffd_queue_001: identifier fault_queue missing from the implementation"


def test_uffd_compiles_for_armv7a_none_eabi_if_std_present():
    # the interception core is a kernel crate — it must build for the bare-metal target
    targets = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True).stdout
    if "armv7a-none-eabi" not in targets:
        pytest.skip("armv7a-none-eabi std not installed")
    vmm_rlib = _build_vmm("armv7a-none-eabi")
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "uffd",
        "-D",
        "warnings",
        "--extern",
        f"rliteos_vmm={vmm_rlib}",
        "--target",
        "armv7a-none-eabi",
        str(UFFD / "src" / "lib.rs"),
        "-o",
        "/tmp/libuffd_arm.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]


def test_prereq_and_revisit_records_are_traceable():
    # REQ_uffd_prereq_001 / REQ_uffd_revisit_001: the feasibility chain and the
    # trigger must exist and reference the multi-process condition.
    doc = load_litespec(str(UFFD_SPEC))
    prereq = next(s for s in doc.specs if s.id == "REQ_uffd_prereq_001")
    assert "multi-process condition" in prereq.source.context_note
    assert prereq.contract.invariants[0].expression.startswith("uffd_feasible")
    revisit = next(s for s in doc.specs if s.id == "REQ_uffd_revisit_001")
    assert "REQ_pt_revisit_001" in revisit.source.context_note
    assert "user-VMM" in revisit.source.context_note


def test_impl_record_documents_the_queue_abstraction():
    # REQ_uffd_queue_001's set abstraction vs the FIFO refinement is explicit
    doc = load_litespec(str(UFFD_SPEC))
    queue = next(s for s in doc.specs if s.id == "REQ_uffd_queue_001")
    assert "membership set" in queue.source.context_note
    assert "FIFO" in queue.source.context_note
    assert "drain empties the set" in queue.source.context_note
