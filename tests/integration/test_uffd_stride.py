# tests/integration/test_uffd_stride.py
#
# Candidate A (plan deviation 3): the model-level consumer wiring — the UFFD
# batch trace feeds an `uffd_fault` probe whose payload run yields the stride
# (REQ_ebpf_stride_001, REQ_uffd_handler_001).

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


def test_uffd_batch_trace_drives_the_stride_probe():
    # build the three kernel crates
    vmm = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_vmm",
        "-D",
        "warnings",
        str(TARGET / "vmm" / "src" / "lib.rs"),
        "-o",
        "/tmp/libstride_vmm.rlib",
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
        "rliteos_vmm=/tmp/libstride_vmm.rlib",
        str(TARGET / "uffd" / "src" / "lib.rs"),
        "-o",
        "/tmp/libstride_uffd.rlib",
    )
    assert uffd.returncode == 0, uffd.stderr[:800]
    ebpf = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_ebpf_lite",
        "-D",
        "warnings",
        str(TARGET / "ebpf_lite" / "src" / "lib.rs"),
        "-o",
        "/tmp/libstride_ebpf.rlib",
    )
    assert ebpf.returncode == 0, ebpf.stderr[:800]

    scenario = textwrap.dedent("""
        extern crate alloc;
        extern crate rliteos_ebpf_lite as ebpf;
        extern crate rliteos_vmm as vmm;
        extern crate uffd;

        fn main() {
            // A synthetic UFFD batch trace with a consecutive run of 3.
            let mut registry = uffd::UffdRegistry::new();
            let mut queue = uffd::FaultQueue::new();
            let mut page_table = vmm::PageTable::new();
            registry.register(0x1000, 0x3000).unwrap();
            for addr in [0x1000u64, 0x1001, 0x1002, 0x2000, 0x2001] {
                queue.enqueue(addr);
            }
            let mut resolved: alloc::vec::Vec<u64> = alloc::vec::Vec::new();
            let results = uffd::Handler { queue: &mut queue, registry: &registry, page_table: &mut page_table }
                .handle_batch(&mut resolved);
            assert_eq!(results.len(), 5, "the batch resolved every fault");

            // The fault sequence becomes `uffd_fault` events; the probe passes
            // the payload through, and stride_report reads the run.
            let mut eb = ebpf::Registry::new();
            let probe: ebpf::Probe = |event, budget| {
                budget.consume(1);
                Some(ebpf::Report { value: event.payload })
            };
            eb.attach("uffd_fault", probe).unwrap();
            let mut payloads: alloc::vec::Vec<u32> = alloc::vec::Vec::new();
            for &addr in &resolved {
                let report = eb.fire(ebpf::Event { name: "uffd_fault", payload: addr as u32 }, 8);
                payloads.push(report[0].unwrap().value);
            }
            let stride = ebpf::stride_report(&payloads);
            assert_eq!(stride, 3, "the consecutive run of 3 is detected across the UFFD batch trace");
            println!("uffd→ebpf stride wiring: stride={stride}");
        }
    """)
    wiring = Path("/tmp/uffd_stride_wiring.rs")
    wiring.write_text(scenario, encoding="utf-8")
    r = _rustc(
        "--extern",
        "uffd=/tmp/libstride_uffd.rlib",
        "--extern",
        "rliteos_vmm=/tmp/libstride_vmm.rlib",
        "--extern",
        "rliteos_ebpf_lite=/tmp/libstride_ebpf.rlib",
        str(wiring),
        "-o",
        "/tmp/uffd_stride_wiring",
    )
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/uffd_stride_wiring"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stderr
    assert "uffd→ebpf stride wiring: stride=3" in run.stdout
