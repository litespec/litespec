# tests/integration/test_control_plane_core.py
#
# The control-plane core conformance (the plan's M2 fourth item): the daemon's
# control protocol sequence — the behaviors the control_probe proved on eco2.

import shutil
import subprocess
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
CORE = REPO / "targets" / "rliteos" / "control_plane" / "core.rs"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def test_control_plane_core_compiles_and_suite_passes(tmp_path):
    out = tmp_path / "libcontrol_plane.rlib"
    r = subprocess.run(
        [
            "rustc",
            "--edition",
            "2021",
            "--crate-type",
            "lib",
            "--crate-name",
            "control_plane",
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
    t = tmp_path / "cp_tests"
    r = subprocess.run(
        ["rustc", "--edition", "2021", "--test", "-D", "warnings", str(CORE), "-o", str(t)],
        capture_output=True,
        text=True,
    )
    assert r.returncode == 0, r.stderr[-400:]
    run = subprocess.run([str(t)], capture_output=True, text=True)
    assert run.returncode == 0, run.stdout[-400:]
    assert "test result: ok. 1 passed" in run.stdout
