# tests/integration/test_uffd_process_wiring.py
#
# Model-level wiring between the UFFD batch handler (REQ_uffd_handler_001) and
# the process core (REQ_pt_thread_model_001): a task waiting on an unresolved
# fault blocks; the batch resolution unblocks it; the task re-enters the
# rotation with the fault page mapped (REQ_uffd_wait_001).

import shutil
import subprocess
import textwrap
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_fault_wait_blocks_and_resolution_unblocks():
    vmm = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_vmm",
        "-D",
        "warnings",
        str(TARGET / "vmm" / "src" / "lib.rs"),
        "-o",
        "/tmp/libwiring_uvmm.rlib",
    )
    assert vmm.returncode == 0, vmm.stderr[:800]
    uffd = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "uffd",
        "-D",
        "warnings",
        "--extern",
        "rliteos_vmm=/tmp/libwiring_uvmm.rlib",
        str(TARGET / "uffd" / "src" / "lib.rs"),
        "-o",
        "/tmp/libwiring_uffd.rlib",
    )
    assert uffd.returncode == 0, uffd.stderr[:800]
    proc = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_process",
        "-D",
        "warnings",
        str(TARGET / "process" / "src" / "lib.rs"),
        "-o",
        "/tmp/libwiring_uproc.rlib",
    )
    assert proc.returncode == 0, proc.stderr[:800]

    scenario = textwrap.dedent("""
        extern crate alloc;
        extern crate rliteos_process as process;
        extern crate rliteos_vmm as vmm;
        extern crate uffd;

        fn main() {
            let mut registry = uffd::UffdRegistry::new();
            let mut queue = uffd::FaultQueue::new();
            let mut page_table = vmm::PageTable::new();
            registry.register(0x1000, 0x2000).unwrap();

            // Task 1 runs and faults on 0x1500; it waits for the resolution.
            let mut table = process::ProcessTable::new();
            table.spawn(1, 0x100);
            table.schedule();
            queue.enqueue(0x1500);
            assert!(table.block(1), "the waiting task blocks on the unresolved fault");
            assert_eq!(table.running(), None);

            // The batch handler resolves the fault (COPY) — the waiter unblocks.
            let mut resolved: alloc::vec::Vec<u64> = alloc::vec::Vec::new();
            let results = uffd::Handler { queue: &mut queue, registry: &registry, page_table: &mut page_table }
                .handle_batch(&mut resolved);
            assert_eq!(results.len(), 1, "the fault resolved");
            assert!(table.unblock(1), "the resolution unblocks the waiter");
            assert_eq!(table.schedule(), Some(1), "the task re-enters the rotation");
            assert!(page_table.translate(0x1500).is_ok(), "the fault page is mapped");
            println!("uffd→process wiring: block on fault, unblock on resolution");
        }
    """)
    wiring = Path("/tmp/uffd_process_wiring.rs")
    wiring.write_text(scenario, encoding="utf-8")
    r = _rustc(
        "--extern",
        "uffd=/tmp/libwiring_uffd.rlib",
        "--extern",
        "rliteos_vmm=/tmp/libwiring_uvmm.rlib",
        "--extern",
        "rliteos_process=/tmp/libwiring_uproc.rlib",
        str(wiring),
        "-o",
        "/tmp/uffd_process_wiring",
    )
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/uffd_process_wiring"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stderr
    assert "uffd→process wiring: block on fault, unblock on resolution" in run.stdout
