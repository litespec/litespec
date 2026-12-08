# tests/integration/test_seam_core.py
#
# The syscall seam core conformance (REQ_seam_linux_table_001 /
# REQ_seam_errno_001): the frozen dispatch table, the negative-errno
# convention, and the three services' handler bindings — host-tested.

import shutil
import subprocess
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
CORE = TARGET / "syscall" / "core.rs"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_seam_core_compiles_and_suite_passes(tmp_path):
    for name, src, deps in [
        ("io_uring", TARGET / "io_uring" / "src" / "lib.rs", []),
        ("rliteos_vmm", TARGET / "vmm" / "src" / "lib.rs", []),
        ("uffd", TARGET / "uffd" / "src" / "lib.rs", ["rliteos_vmm"]),
        ("ebpf_lite", TARGET / "ebpf_lite" / "src" / "lib.rs", []),
    ]:
        dep_out = tmp_path / f"lib{name}.rlib"
        args = ["--crate-type", "lib", "--crate-name", name, "-D", "warnings", "-L", f"dependency={tmp_path}"]
        for d in deps:
            args += ["--extern", f"{d}={tmp_path}/lib{d}.rlib"]
        r = _rustc(*args, str(src), "-o", str(dep_out))
        assert r.returncode == 0, r.stderr[-400:]
    externs = [
        "--extern",
        f"io_uring={tmp_path}/libio_uring.rlib",
        "--extern",
        f"uffd={tmp_path}/libuffd.rlib",
        "--extern",
        f"ebpf_lite={tmp_path}/libebpf_lite.rlib",
    ]
    out = tmp_path / "libseam.rlib"
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "syscall",
        "-D",
        "warnings",
        "-L",
        f"dependency={tmp_path}",
        *externs,
        str(CORE),
        "-o",
        str(out),
    )
    assert r.returncode == 0, r.stderr[-400:]
    t = tmp_path / "seam_tests"
    r = _rustc("--test", "-D", "warnings", "-L", f"dependency={tmp_path}", *externs, str(CORE), "-o", str(t))
    assert r.returncode == 0, r.stderr[-400:]
    run = subprocess.run([str(t)], capture_output=True, text=True)
    assert run.returncode == 0, run.stdout[-400:]
    assert "test result: ok. 5 passed" in run.stdout
