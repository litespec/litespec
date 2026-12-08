# tests/integration/test_daemon_core.py
#
# The klnk-daemon harness conformance (the plan's M3): the boot sequence
# composes the M2 crates, serves the control_probe's sequence, and runs the
# fault-serving round with the stride publication.

import shutil
import subprocess
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
DAEMON = TARGET / "daemon" / "core.rs"
CONFIG = TARGET / "config" / "core.rs"
CONTROL = TARGET / "control_plane" / "core.rs"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_daemon_core_compiles_and_suite_passes(tmp_path):
    for name, src, deps in [
        ("config_core", CONFIG, []),
        ("control_plane", CONTROL, []),
        ("rliteos_vmm", TARGET / "vmm" / "src" / "lib.rs", []),
        ("kernel_mm", TARGET / "kernel_mm" / "src" / "lib.rs", []),
        ("uffd", TARGET / "uffd" / "src" / "lib.rs", ["rliteos_vmm"]),
        ("ebpf_lite", TARGET / "ebpf_lite" / "src" / "lib.rs", []),
        ("io_uring", TARGET / "io_uring" / "src" / "lib.rs", []),
        ("block_bridge", TARGET / "block-bridge" / "src" / "lib.rs", []),
    ]:
        out = tmp_path / f"lib{name}.rlib"
        args = ["--crate-type", "lib", "--crate-name", name, "-D", "warnings", "-L", f"dependency={tmp_path}"]
        for d in deps:
            args += ["--extern", f"{d}={tmp_path}/lib{d}.rlib"]
        r = _rustc(*args, str(src), "-o", str(out))
        assert r.returncode == 0, r.stderr[-400:]

    externs = [
        "--extern",
        f"config_core={tmp_path}/libconfig_core.rlib",
        "--extern",
        f"control_plane={tmp_path}/libcontrol_plane.rlib",
        "--extern",
        f"uffd={tmp_path}/libuffd.rlib",
        "--extern",
        f"ebpf_lite={tmp_path}/libebpf_lite.rlib",
        "--extern",
        f"kernel_mm={tmp_path}/libkernel_mm.rlib",
        "--extern",
        f"io_uring={tmp_path}/libio_uring.rlib",
        "--extern",
        f"block_bridge={tmp_path}/libblock_bridge.rlib",
    ]
    daemon_out = tmp_path / "libdaemon.rlib"
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "daemon",
        "-D",
        "warnings",
        "-L",
        f"dependency={tmp_path}",
        *externs,
        str(DAEMON),
        "-o",
        str(daemon_out),
    )
    assert r.returncode == 0, r.stderr[-400:]
    t = tmp_path / "daemon_tests"
    r = _rustc("--test", "-D", "warnings", "-L", f"dependency={tmp_path}", *externs, str(DAEMON), "-o", str(t))
    assert r.returncode == 0, r.stderr[-400:]
    run = subprocess.run([str(t)], capture_output=True, text=True)
    assert run.returncode == 0, run.stdout[-400:]
    assert "test result: ok. 3 passed" in run.stdout
