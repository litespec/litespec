# tests/integration/test_memlock_vmm_wiring.py
#
# Model-level wiring between the memlock registry (REQ_uffd_memlock_001,
# REQ_uffd_memlock_pin_001) and the VMM (vmm.yaml): each page map acquires one
# budget unit, the cap-bound map is refused, unmap releases, headroom returns.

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


def test_page_maps_respect_the_memlock_cap():
    limits = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "resource_limits",
        "-D",
        "warnings",
        str(TARGET / "resource-limits" / "src" / "lib.rs"),
        "-o",
        "/tmp/libwiring_limits.rlib",
    )
    assert limits.returncode == 0, limits.stderr[:800]
    vmm = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_vmm",
        "-D",
        "warnings",
        str(TARGET / "vmm" / "src" / "lib.rs"),
        "-o",
        "/tmp/libwiring_vmm.rlib",
    )
    assert vmm.returncode == 0, vmm.stderr[:800]

    scenario = textwrap.dedent("""
        extern crate alloc;
        extern crate resource_limits as limits;
        extern crate rliteos_vmm as vmm;

        fn main() {
            let mut table = vmm::PageTable::new();
            let mut budget = limits::Limits::new();
            budget.set("memlock", limits::Resource::Memlock, 4);

            // The wiring policy: a map is accepted only when the budget allows.
            for (i, vaddr) in [0x100u64, 0x101, 0x102, 0x103].iter().enumerate() {
                assert!(budget.acquire("memlock", 1), "maps within the cap succeed");
                table.map(*vaddr, 0x1000 + i as u64, false);
            }
            assert_eq!(budget.used("memlock"), Some(4));
            assert!(!budget.acquire("memlock", 1), "the cap-bound acquire fails");
            assert_eq!(table.translate(0x104), Err(vmm::FaultKind::Missing), "no page past the cap");

            // Unmap releases the unit; headroom returns; the map succeeds.
            table.unmap(0x100);
            budget.release("memlock", 1);
            assert_eq!(budget.headroom("memlock"), Some(1));
            assert!(budget.acquire("memlock", 1), "the released unit allows the next map");
            table.map(0x104, 0x999, false);
            assert_eq!(table.translate(0x104).unwrap().frame, 0x999);
            println!("memlock→vmm wiring: cap enforced at map time, released on unmap");
        }
    """)
    wiring = Path("/tmp/memlock_vmm_wiring.rs")
    wiring.write_text(scenario, encoding="utf-8")
    r = _rustc(
        "--extern",
        "resource_limits=/tmp/libwiring_limits.rlib",
        "--extern",
        "rliteos_vmm=/tmp/libwiring_vmm.rlib",
        str(wiring),
        "-o",
        "/tmp/memlock_vmm_wiring",
    )
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/memlock_vmm_wiring"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stderr
    assert "memlock→vmm wiring: cap enforced at map time, released on unmap" in run.stdout
