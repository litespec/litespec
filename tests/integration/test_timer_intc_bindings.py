# tests/integration/test_timer_intc_bindings.py
#
# Timer and interrupt-controller driver binding conformance. The timer/intc cores (targets/rliteos/drivers/{timer,intc}/core.rs) and their MMIO + port-I/O bindings are implemented per the requirement specs. These tests pin the cross-ISA same-logic discharges and the LIR traceability, mirroring the UART conformance suite.

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.hoare import derive_hoare_decomposition
from litespec.lir.parser import parse_effect
from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
HAL_CORE = REPO / "targets" / "rliteos" / "hal-core"
DRIVERS = REPO / "targets" / "rliteos" / "drivers"
SPEC = REPO / "targets" / "rliteos" / "spec" / "requirements"
LIR = SPEC / "lir"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


@pytest.fixture(scope="module")
def hal_core_rlib(tmp_path_factory):
    out = tmp_path_factory.mktemp("hal") / "libhal_core.rlib"
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "hal_core",
        "-D",
        "warnings",
        str(HAL_CORE / "src" / "lib.rs"),
        "-o",
        str(out),
    )
    assert r.returncode == 0, r.stderr[:800]
    return out


@pytest.mark.parametrize("module,expected", [("timer", "ok. 2 passed"), ("intc", "ok. 3 passed")])
def test_dual_isa_same_logic(hal_core_rlib, module, expected):
    r = _rustc(
        "--test",
        "-D",
        "warnings",
        "--extern",
        f"hal_core={hal_core_rlib}",
        str(DRIVERS / module / "dual_isa_test.rs"),
        "-o",
        f"/tmp/{module}_dual_test",
    )
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run([f"/tmp/{module}_dual_test"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout
    assert f"test result: {expected}" in run.stdout


@pytest.mark.parametrize(
    "spec_file,trace",
    [
        ("drivers_timer.yaml", {"REQ_timer_set_001": ["ticks"]}),
        ("drivers_intc.yaml", {"REQ_intc_enable_001": ["enabled"], "REQ_intc_ack_001": ["pending"]}),
    ],
)
def test_requirement_lir_is_load_bearing(spec_file, trace):
    doc = load_litespec(str(SPEC / spec_file))
    module = spec_file.removesuffix(".yaml")  # the LIR folder is the spec stem
    driver_dir = module.removeprefix("drivers_")
    source = "\n".join(p.read_text() for p in sorted((DRIVERS / driver_dir).glob("**/*.rs")))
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
            assert (LIR / module / f"{spec.id}.lir").exists(), f"{spec.id}: LIR artifact missing"
            for ident in trace.get(spec.id, []):
                assert ident in source, f"{spec.id}: identifier {ident!r} missing from the driver sources"
                assert ident in action.effect, f"{spec.id}: identifier {ident!r} missing from its LIR"
