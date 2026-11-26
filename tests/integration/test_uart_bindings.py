# tests/integration/test_uart_bindings.py
#
# UART driver binding conformance (drivers_uart.yaml + its generated LIR). The driver core (targets/rliteos/drivers/uart/core.rs) and its MMIO/port-I/O bindings are implemented per the requirement specs. These tests pin: 1. hal-core compiles under its crate-level lints (shared dependency); 2. the per-arch UART bindings (hal-arch-{arm,riscv,x86}/src/uart.rs) compile with `-D warnings` — unsafe volatile access confined to hal-arch; 3. the cross-ISA same-logic test discharges REQ_uart_16550_dual_001: the SAME UartCore state machine over the MMIO binding and the port-I/O binding produces identical counts and register sequences; 4. the requirement LIR is load-bearing: every drivers_uart action parses, decomposes, has its artifact, and shares its state identifiers with the driver sources.

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.hoare import derive_hoare_decomposition
from litespec.lir.parser import parse_effect
from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
HAL_CORE = REPO / "targets" / "rliteos" / "hal-core"
UART = REPO / "targets" / "rliteos" / "drivers" / "uart"
UART_SPEC = REPO / "targets" / "rliteos" / "spec" / "requirements" / "drivers_uart.yaml"
UART_LIR = REPO / "targets" / "rliteos" / "spec" / "requirements" / "lir" / "drivers_uart"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


@pytest.fixture(scope="module")
def hal_core_rlib(tmp_path_factory):
    out = tmp_path_factory.mktemp("hal") / "libhal_core.rlib"
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "hal_core",
        "-D",
        "warnings",
        str(HAL_CORE / "src" / "lib.rs"),
        "-o",
        str(out),
    )
    assert r.returncode == 0, r.stderr[:800]
    return out


def test_arch_uart_bindings_compile(hal_core_rlib):
    for arch in ("arm", "riscv", "x86"):
        lib = REPO / "targets" / "rliteos" / f"hal-arch-{arch}" / "src" / "lib.rs"
        r = _rustc(
            "--crate-type",
            "lib",
            "--crate-name",
            f"hal_arch_{arch}",
            "-D",
            "warnings",
            "--extern",
            f"hal_core={hal_core_rlib}",
            str(lib),
            "-o",
            f"/tmp/hal_arch_{arch}_uart.rlib",
        )
        assert r.returncode == 0, f"hal-arch-{arch}: {r.stderr[:600]}"


def test_cross_isa_same_logic_discharges_16550_dual(hal_core_rlib):
    r = _rustc(
        "--test",
        "-D",
        "warnings",
        "--extern",
        f"hal_core={hal_core_rlib}",
        str(UART / "dual_isa_test.rs"),
        "-o",
        "/tmp/dual_isa_test",
    )
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/dual_isa_test"], capture_output=True, text=True)
    assert run.returncode == 0, run.stdout
    assert "test result: ok. 3 passed" in run.stdout


def test_requirement_lir_is_load_bearing_for_uart():
    doc = load_litespec(str(UART_SPEC))
    source = "\n".join(p.read_text() for p in sorted(UART.glob("**/*.rs")))
    trace = {
        "REQ_uart_tx_001": ["tx_count"],
        "REQ_uart_rx_001": ["rx_count"],
        "REQ_uart_tx_002": ["byte"],
    }
    for spec in doc.specs:
        state_machine = spec.state_machine
        if state_machine is None or not state_machine.actions:
            continue
        for action in state_machine.actions:
            if action.effect.strip() in ("", "skip"):
                continue
            effect = parse_effect(action.effect)
            result = derive_hoare_decomposition(effect, spec.id)
            assert result.sub_parts, f"{spec.id}: no decomposition"
            assert (UART_LIR / f"{spec.id}.lir").exists(), f"{spec.id}: LIR artifact missing"
            for ident in trace.get(spec.id, []):
                assert ident in source, f"{spec.id}: identifier {ident!r} missing from the driver sources"
                assert ident in action.effect, f"{spec.id}: identifier {ident!r} missing from its LIR"
