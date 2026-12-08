# tests/integration/test_config_core.py
#
# The daemon configuration layer conformance (the plan's M2 third item): the
# virthub.toml key set with the reference defaults and the section-tracked
# parser, host-tested.

import shutil
import subprocess
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
CORE = REPO / "targets" / "rliteos" / "config" / "core.rs"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def test_config_core_compiles_and_suite_passes(tmp_path):
    out = tmp_path / "libconfig_core.rlib"
    r = subprocess.run(
        [
            "rustc",
            "--edition",
            "2021",
            "--crate-type",
            "lib",
            "--crate-name",
            "config_core",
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
    t = tmp_path / "config_tests"
    r = subprocess.run(
        ["rustc", "--edition", "2021", "--test", "-D", "warnings", str(CORE), "-o", str(t)],
        capture_output=True,
        text=True,
    )
    assert r.returncode == 0, r.stderr[-400:]
    run = subprocess.run([str(t)], capture_output=True, text=True)
    assert run.returncode == 0, run.stdout[-400:]
    assert "test result: ok. 2 passed" in run.stdout
