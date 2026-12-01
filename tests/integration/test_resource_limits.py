# tests/integration/test_resource_limits.py
#
# Resource-limit registry conformance (REQ_uffd_memlock_001).

import shutil
import subprocess
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
CRATE = REPO / "targets" / "rliteos" / "resource-limits"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def test_resource_limits_compiles():
    r = subprocess.run(
        [
            "rustc",
            "--edition",
            "2021",
            "--crate-type",
            "lib",
            "--crate-name",
            "resource_limits",
            "-D",
            "warnings",
            str(CRATE / "src" / "lib.rs"),
            "-o",
            "/tmp/libreslimits_test.rlib",
        ],
        capture_output=True,
        text=True,
    )
    assert r.returncode == 0, r.stderr[:800]


def test_resource_limits_suite_passes():
    r = subprocess.run(
        [
            "rustc",
            "--edition",
            "2021",
            "--test",
            "-D",
            "warnings",
            str(CRATE / "src" / "lib.rs"),
            "-o",
            "/tmp/reslimits_tests",
        ],
        capture_output=True,
        text=True,
    )
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/reslimits_tests"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout
    assert "test result: ok. 4 passed" in run.stdout
