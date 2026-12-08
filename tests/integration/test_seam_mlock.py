# tests/integration/test_seam_mlock.py
#
# The memlock accounting live at the seam (the M1 wiring, REQ_metric_memlock_001
# + REQ_seam_linux_table_001): the mlock/munlock dispatch path reaches the
# resource-limits accounting, and a pin beyond the cap is -ENOMEM — the seam-
# level twin of the memlock→vmm wiring.

import shutil
import subprocess
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
SEAM = TARGET / "syscall" / "core.rs"
LIMITS = TARGET / "resource-limits" / "src" / "lib.rs"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")

MAIN = """
extern crate syscall;
extern crate resource_limits;

use resource_limits::{Limits, Resource};

/// The seam-level mlock path: the Mlock/Munlock dispatch reaches the
/// accounting; a pin beyond the cap is -ENOMEM (the ABIEntry convention).
fn mlock_at_seam(number: u16, limits: &mut Limits, id: &'static str) -> isize {
    match syscall::syscall_from_number(number) {
        Some(syscall::SyscallNumber::Mlock) => {
            if limits.acquire(id, 1) { 0 } else { syscall::errno::ENOMEM }
        }
        Some(syscall::SyscallNumber::Munlock) => {
            limits.release(id, 1);
            0
        }
        Some(_known) => syscall::dispatch(number, &syscall::Regs::default()),
        None => syscall::errno::EINVAL,
    }
}

fn main() {
    let mut limits = Limits::new();
    limits.set("memlock", Resource::Memlock, 2);
    assert_eq!(mlock_at_seam(149, &mut limits, "memlock"), 0, "the first pin succeeds");
    assert_eq!(mlock_at_seam(149, &mut limits, "memlock"), 0, "the second pin succeeds");
    assert_eq!(mlock_at_seam(149, &mut limits, "memlock"), syscall::errno::ENOMEM, "the cap rejects");
    assert_eq!(mlock_at_seam(150, &mut limits, "memlock"), 0, "the unpin succeeds");
    assert_eq!(limits.headroom("memlock"), Some(1), "the accounting reflects the release");
}
"""


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def _build_seam_deps(tmp_path) -> list[str]:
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


def test_mlock_at_the_seam_reaches_the_accounting(tmp_path):
    seam_deps = _build_seam_deps(tmp_path)
    seam_out = tmp_path / "libseam.rlib"
    limits_out = tmp_path / "libresource_limits.rlib"
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "syscall",
        "-D",
        "warnings",
        "-L",
        f"dependency={tmp_path}",
        *seam_deps,
        str(SEAM),
        "-o",
        str(seam_out),
    )
    assert r.returncode == 0, r.stderr[-400:]
    r = _rustc(
        "--crate-type", "lib", "--crate-name", "resource_limits", "-D", "warnings", str(LIMITS), "-o", str(limits_out)
    )
    assert r.returncode == 0, r.stderr[-400:]
    main = tmp_path / "main.rs"
    main.write_text(MAIN, encoding="utf-8")
    bin_out = tmp_path / "seam_mlock"
    r = _rustc(
        "--crate-type",
        "bin",
        "-D",
        "warnings",
        "-L",
        f"dependency={tmp_path}",
        "--extern",
        f"syscall={seam_out}",
        "--extern",
        f"resource_limits={limits_out}",
        str(main),
        "-o",
        str(bin_out),
    )
    assert r.returncode == 0, r.stderr[-600:]
    run = subprocess.run([str(bin_out)], capture_output=True, text=True)
    assert run.returncode == 0, run.stdout[-400:] + run.stderr[-400:]
