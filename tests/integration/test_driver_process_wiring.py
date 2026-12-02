# tests/integration/test_driver_process_wiring.py
#
# Model-level wiring between the driver domain's park/wake discipline
# (REQ_dd_depend_001) and the process core's task states (REQ_pt_thread_model_001):
# a parked dependent probe blocks a task; the provider notification unblocks it;
# the state-driven re-check at park time makes wakeups unlosable.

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


def test_parked_probe_blocks_and_provider_wake_unblocks():
    dd = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_driver_domain",
        "-D",
        "warnings",
        str(TARGET / "driver_domain" / "src" / "lib.rs"),
        "-o",
        "/tmp/libwiring_dd.rlib",
    )
    assert dd.returncode == 0, dd.stderr[:800]
    proc = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_process",
        "-D",
        "warnings",
        str(TARGET / "process" / "src" / "lib.rs"),
        "-o",
        "/tmp/libwiring_proc.rlib",
    )
    assert proc.returncode == 0, proc.stderr[:800]

    scenario = textwrap.dedent("""
        extern crate alloc;
        extern crate rliteos_driver_domain as dd;
        extern crate rliteos_process as process;

        struct NeedsProvider;
        impl dd::DriverOps for NeedsProvider {
            fn name(&self) -> &'static str { "needs_provider" }
            fn probe(&self, _device: dd::DeviceId) -> bool { false }
        }
        struct TheProvider;
        impl dd::DriverOps for TheProvider {
            fn name(&self) -> &'static str { "the_provider" }
            fn probe(&self, _device: dd::DeviceId) -> bool { true }
        }

        fn main() {
            let mut registry = dd::Registry::new(2);
            // Device 0 depends on the provider device 1.
            registry.register(
                dd::DriverDescriptor {
                    id: dd::DriverId(0),
                    name: "needs_provider",
                    devices: &[dd::DeviceId(0)],
                    depends_on: &[dd::DeviceId(1)],
                    provides: None,
                    score: 1,
                },
                &NeedsProvider,
            );

            // The wait task is running.
            let mut table = process::ProcessTable::new();
            table.spawn(1, 0x100);
            table.schedule();
            assert_eq!(table.running(), Some(1));

            // Park the dependent: deps unsatisfied -> the task blocks.
            match registry.park(dd::DeviceId(0)) {
                dd::ParkOutcome::Parked => { assert!(table.block(1)); }
                dd::ParkOutcome::Retry => panic!("deps unsatisfied yet — must park"),
            }
            assert_eq!(table.running(), None, "the wait task is blocked");

            // The provider registers: the wake unblocks the task.
            registry.register(
                dd::DriverDescriptor {
                    id: dd::DriverId(1),
                    name: "the_provider",
                    devices: &[dd::DeviceId(1)],
                    depends_on: &[],
                    provides: Some(dd::DeviceId(1)),
                    score: 1,
                },
                &TheProvider,
            );
            registry.notify_provider_available(dd::DeviceId(1));

            // State-driven re-check: the next park is Retry (no lost wakeup),
            // and the task re-enters the rotation.
            match registry.park(dd::DeviceId(0)) {
                dd::ParkOutcome::Retry => { assert!(table.unblock(1)); }
                dd::ParkOutcome::Parked => panic!("provider available — wakeup lost"),
            }
            assert_eq!(table.schedule(), Some(1), "the unblocked task runs again");
            println!("park→block / provider→unblock wiring: wakeup delivered");
        }
    """)
    wiring = Path("/tmp/driver_process_wiring.rs")
    wiring.write_text(scenario, encoding="utf-8")
    r = _rustc(
        "--extern",
        "rliteos_driver_domain=/tmp/libwiring_dd.rlib",
        "--extern",
        "rliteos_process=/tmp/libwiring_proc.rlib",
        str(wiring),
        "-o",
        "/tmp/driver_process_wiring",
    )
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/driver_process_wiring"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stderr
    assert "park→block / provider→unblock wiring: wakeup delivered" in run.stdout
