# tests/integration/test_executor_core.py
#
# The rliteos executor conformance (REQ_exec_core_001 / REQ_exec_completion_001):
# the runtime core IS the priority scheduler; the UFFD batch and the io_uring
# ring drain into wake-ups — the Tokio replacement at the model level.

import shutil
import subprocess
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
EXECUTOR = TARGET / "executor" / "core.rs"
PROCESS = TARGET / "process" / "src" / "lib.rs"
IOURING = TARGET / "io_uring" / "src" / "lib.rs"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_executor_core_compiles_and_suite_passes(tmp_path):
    process_out = tmp_path / "libprocess.rlib"
    r = _rustc("--crate-type", "lib", "--crate-name", "process", "-D", "warnings", str(PROCESS), "-o", str(process_out))
    assert r.returncode == 0, r.stderr[-400:]
    iou_out = tmp_path / "libio_uring.rlib"
    r = _rustc("--crate-type", "lib", "--crate-name", "io_uring", "-D", "warnings", str(IOURING), "-o", str(iou_out))
    assert r.returncode == 0, r.stderr[-400:]
    ex_out = tmp_path / "libexecutor.rlib"
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "executor",
        "-D",
        "warnings",
        "-L",
        f"dependency={tmp_path}",
        "--extern",
        f"process={process_out}",
        "--extern",
        f"io_uring={iou_out}",
        str(EXECUTOR),
        "-o",
        str(ex_out),
    )
    assert r.returncode == 0, r.stderr[-400:]
    t = tmp_path / "executor_tests"
    r = _rustc(
        "--test",
        "-D",
        "warnings",
        "-L",
        f"dependency={tmp_path}",
        "--extern",
        f"process={process_out}",
        "--extern",
        f"io_uring={iou_out}",
        str(EXECUTOR),
        "-o",
        str(t),
    )
    assert r.returncode == 0, r.stderr[-400:]
    run = subprocess.run([str(t)], capture_output=True, text=True)
    assert run.returncode == 0, run.stdout[-400:]
    assert "test result: ok. 3 passed" in run.stdout
