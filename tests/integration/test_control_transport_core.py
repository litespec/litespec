# tests/integration/test_control_transport_core.py
#
# The control-transport framing conformance: the real wire protocol's
# 6-byte-header envelope (version/length/flags) with the guards.

import shutil
import subprocess
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
CORE = REPO / "targets" / "rliteos" / "control_transport" / "core.rs"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def test_control_transport_core_compiles_and_suite_passes(tmp_path):
    out = tmp_path / "libcontrol_transport.rlib"
    r = subprocess.run(
        [
            "rustc",
            "--edition",
            "2021",
            "--crate-type",
            "lib",
            "--crate-name",
            "control_transport",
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
    t = tmp_path / "ct_tests"
    r = subprocess.run(
        ["rustc", "--edition", "2021", "--test", "-D", "warnings", str(CORE), "-o", str(t)],
        capture_output=True,
        text=True,
    )
    assert r.returncode == 0, r.stderr[-400:]
    run = subprocess.run([str(t)], capture_output=True, text=True)
    assert run.returncode == 0, run.stdout[-400:]
    assert "test result: ok. 2 passed" in run.stdout
