# tests/integration/test_net_core.py
#
# The network driver core conformance (REQ_drv_net_001): the descriptor-ring
# state machine compiles with -D warnings and the suite passes — the 7th
# driver core, host-testable with no ISA knowledge.

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
CORE = TARGET / "drivers" / "net" / "core.rs"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_net_core_compiles_and_suite_passes(tmp_path):
    out = tmp_path / "libnet_core.rlib"
    r = _rustc("--crate-type", "lib", "--crate-name", "net_core", "-D", "warnings", str(CORE), "-o", str(out))
    assert r.returncode == 0, r.stderr[-400:]
    t = tmp_path / "net_tests"
    r = _rustc("--test", "-D", "warnings", str(CORE), "-o", str(t))
    assert r.returncode == 0, r.stderr[-400:]
    run = subprocess.run([str(t)], capture_output=True, text=True)
    assert run.returncode == 0, run.stdout[-400:]
    assert "test result: ok. 1 passed" in run.stdout


def test_net_core_spec_record_carries_the_ring_lir():
    doc = load_litespec(str(TARGET / "spec" / "requirements" / "drivers_net.yaml"))
    record = next(s for s in doc.specs if s.id == "REQ_drv_net_001")
    assert record.state_machine is not None and record.state_machine.actions
