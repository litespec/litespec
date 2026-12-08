# tests/integration/test_seam_metrics.py
#
# The M5 metric harness at the seam level: the three metrics measured against
# their recorded model-level baselines — the stride report end-to-end (the
# daemon's fault round), the UFFD batch's one-round drain, and the memlock
# enforcement.

import shutil
import subprocess
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")

MAIN = """
extern crate uffd;
extern crate resource_limits;

fn main() {
    // metric 2 (REQ_metric_uffd_batch_001): the one-round drain — a batch of
    // three enqueued faults drains in ONE round, in order, none lost.
    let mut queue = uffd::FaultQueue::new();
    for addr in [0x1u64, 0x2, 0x3] {
        queue.enqueue(addr);
    }
    assert!(queue.token(), "the wake token is set");
    let drained = queue.drain();
    assert_eq!(drained, vec![0x1, 0x2, 0x3], "the batch drains in one round, in order");

    // metric 3 (REQ_metric_memlock_001): the enforcement — a pin beyond the
    // cap is rejected (the R165 seam wiring's accounting).
    let mut limits = resource_limits::Limits::new();
    limits.set("memlock", resource_limits::Resource::Memlock, 1);
    assert!(limits.acquire("memlock", 1), "the first pin succeeds");
    assert!(!limits.acquire("memlock", 1), "the cap rejects the second pin");
    limits.release("memlock", 1);
    assert_eq!(limits.headroom("memlock"), Some(1), "the release reflects");
}
"""


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_the_metrics_hold_at_the_seam(tmp_path):
    uffd_out = tmp_path / "libuffd.rlib"
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "uffd",
        "-D",
        "warnings",
        str(TARGET / "uffd" / "src" / "lib.rs"),
        "-o",
        str(uffd_out),
    )
    # the uffd crate depends on the vmm
    vmm_out = tmp_path / "librliteos_vmm.rlib"
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_vmm",
        "-D",
        "warnings",
        str(TARGET / "vmm" / "src" / "lib.rs"),
        "-o",
        str(vmm_out),
    )
    assert r.returncode == 0, r.stderr[-400:]
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "uffd",
        "-D",
        "warnings",
        "-L",
        f"dependency={tmp_path}",
        "--extern",
        f"rliteos_vmm={vmm_out}",
        str(TARGET / "uffd" / "src" / "lib.rs"),
        "-o",
        str(uffd_out),
    )
    assert r.returncode == 0, r.stderr[-400:]
    limits_out = tmp_path / "libresource_limits.rlib"
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "resource_limits",
        "-D",
        "warnings",
        str(TARGET / "resource-limits" / "src" / "lib.rs"),
        "-o",
        str(limits_out),
    )
    assert r.returncode == 0, r.stderr[-400:]
    main = tmp_path / "main.rs"
    main.write_text(MAIN, encoding="utf-8")
    bin_out = tmp_path / "seam_metrics"
    r = _rustc(
        "--crate-type",
        "bin",
        "-D",
        "warnings",
        "-L",
        f"dependency={tmp_path}",
        "--extern",
        f"uffd={uffd_out}",
        "--extern",
        f"resource_limits={limits_out}",
        str(main),
        "-o",
        str(bin_out),
    )
    assert r.returncode == 0, r.stderr[-600:]
    run = subprocess.run([str(bin_out)], capture_output=True, text=True)
    assert run.returncode == 0, run.stdout[-400:] + run.stderr[-400:]


def test_the_stride_metric_rides_the_daemon_round():
    # metric 1 (REQ_metric_stride_001) is measured by the daemon's fault round
    # (test_daemon_core.py) — the stride=3 publication; this pins the record.
    from litespec.serialization import load_litespec

    doc = load_litespec(str(TARGET / "spec" / "requirements" / "metrics.yaml"))
    record = next(s for s in doc.specs if s.id == "REQ_metric_stride_001")
    assert record.source.context_note
