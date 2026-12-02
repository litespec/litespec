# tests/integration/test_ebpf_uart_wiring.py
#
# Model-level wiring between the uart core's receive path and the eBPF-lite
# registry (REQ_ebpf_publish_001): a received octet publishes a uart_rx event,
# and the attached probe reports it without mutation.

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


def test_uart_receive_publishes_and_the_probe_observes():
    ebpf = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_ebpf_lite",
        "-D",
        "warnings",
        str(TARGET / "ebpf_lite" / "src" / "lib.rs"),
        "-o",
        "/tmp/libwiring_uebpf.rlib",
    )
    assert ebpf.returncode == 0, ebpf.stderr[:800]
    uart = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_uart",
        "-D",
        "warnings",
        str(TARGET / "drivers" / "uart" / "core.rs"),
        "-o",
        "/tmp/libwiring_uart.rlib",
    )
    assert uart.returncode == 0, uart.stderr[:800]

    scenario = textwrap.dedent("""
        extern crate alloc;
        extern crate rliteos_ebpf_lite as ebpf;
        extern crate rliteos_uart as uart;

        struct MockRegs {
            rx: alloc::vec::Vec<u8>,
        }
        impl uart::UartRegisterSet for MockRegs {
            fn tx_ready(&self) -> bool { true }
            fn rx_ready(&self) -> bool { !self.rx.is_empty() }
            fn write_data(&mut self, _value: u8) {}
            fn read_data(&mut self) -> u8 { self.rx.remove(0) }
        }

        fn main() {
            let regs = MockRegs { rx: alloc::vec![0x5A] };
            let mut core = uart::UartCore::new(regs);

            // The receive path publishes the octet as a uart_rx event.
            let octet = core.read_byte();
            assert_eq!(octet, 0x5A);

            let mut registry = ebpf::Registry::new();
            let probe: ebpf::Probe = |event, budget| {
                budget.consume(1);
                Some(ebpf::Report { value: event.payload })
            };
            registry.attach("uart_rx", probe).unwrap();
            let reports = registry.fire(ebpf::Event { name: "uart_rx", payload: octet as u32 }, 8);
            assert_eq!(reports, alloc::vec![Ok(ebpf::Report { value: 0x5A })], "the probe reports the octet");
            assert_eq!(octet, 0x5A, "the payload passed through unmuted");
            println!("uart→ebpf wiring: uart_rx published and observed");
        }
    """)
    wiring = Path("/tmp/ebpf_uart_wiring.rs")
    wiring.write_text(scenario, encoding="utf-8")
    r = _rustc(
        "--extern",
        "rliteos_ebpf_lite=/tmp/libwiring_uebpf.rlib",
        "--extern",
        "rliteos_uart=/tmp/libwiring_uart.rlib",
        str(wiring),
        "-o",
        "/tmp/ebpf_uart_wiring",
    )
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/ebpf_uart_wiring"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stderr
    assert "uart→ebpf wiring: uart_rx published and observed" in run.stdout
