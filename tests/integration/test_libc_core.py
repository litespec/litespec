# tests/integration/test_libc_core.py
#
# The libc layer core conformance (REQ_libc_surface_001 / REQ_libc_binding_001 /
# REQ_libc_errno_001): the measured wrapper set binds 1:1 to the frozen table
# and translates the negative errno, host-tested against the seam core.

import shutil
import subprocess
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
SEAM = TARGET / "syscall" / "core.rs"
LIBC = TARGET / "libc" / "core.rs"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def _build_syscall_deps(tmp_path) -> list[str]:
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
    return [
        "--extern",
        f"io_uring={tmp_path}/libio_uring.rlib",
        "--extern",
        f"uffd={tmp_path}/libuffd.rlib",
        "--extern",
        f"ebpf_lite={tmp_path}/libebpf_lite.rlib",
    ]


def test_libc_core_compiles_and_suite_passes(tmp_path):
    syscall_deps = _build_syscall_deps(tmp_path)
    syscall_out = tmp_path / "libsyscall.rlib"
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "syscall",
        "-D",
        "warnings",
        "-L",
        f"dependency={tmp_path}",
        *syscall_deps,
        str(SEAM),
        "-o",
        str(syscall_out),
    )
    assert r.returncode == 0, r.stderr[-400:]
    libc_out = tmp_path / "liblibc_core.rlib"
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "libc_core",
        "-D",
        "warnings",
        "-L",
        f"dependency={tmp_path}",
        "--extern",
        f"syscall={syscall_out}",
        str(LIBC),
        "-o",
        str(libc_out),
    )
    assert r.returncode == 0, r.stderr[-400:]
    t = tmp_path / "libc_tests"
    r = _rustc(
        "--test",
        "-D",
        "warnings",
        "-L",
        f"dependency={tmp_path}",
        "--extern",
        f"syscall={syscall_out}",
        str(LIBC),
        "-o",
        str(t),
    )
    assert r.returncode == 0, r.stderr[-400:]
    run = subprocess.run([str(t)], capture_output=True, text=True)
    assert run.returncode == 0, run.stdout[-400:]
    assert "test result: ok. 3 passed" in run.stdout
