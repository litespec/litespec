# tests/integration/test_pagemmu_core.py
#
# The PageMmu walk core conformance (REQ_hal_pagemmu_001): the two-level walk
# with the 2M huge path, host-tested.

import shutil
import subprocess
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
CORE = REPO / "targets" / "rliteos" / "pagemmu" / "core.rs"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def test_pagemmu_core_compiles_and_suite_passes(tmp_path):
    out = tmp_path / "libpagemmu.rlib"
    r = subprocess.run(
        [
            "rustc",
            "--edition",
            "2021",
            "--crate-type",
            "lib",
            "--crate-name",
            "pagemmu",
            "-D",
            "warnings",
            str(CORE),
            "-o",
            str(out),
        ],
        capture_output=True,
        text=True,
    )
    assert r.returncode == 0, r.stderr[-400:]
    t = tmp_path / "pagemmu_tests"
    r = subprocess.run(
        ["rustc", "--edition", "2021", "--test", "-D", "warnings", str(CORE), "-o", str(t)],
        capture_output=True,
        text=True,
    )
    assert r.returncode == 0, r.stderr[-400:]
    run = subprocess.run([str(t)], capture_output=True, text=True)
    assert run.returncode == 0, run.stdout[-400:]
    assert "test result: ok. 1 passed" in run.stdout
