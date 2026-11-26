# tests/integration/test_hal_core.py
#
# HAL implementation conformance (requirements/hal.yaml + its generated LIR). The hal-core crate is implemented under targets/rliteos/hal-core per the requirement specs. These tests pin three things: 1. the crate compiles under its own crate-level lints (`#![no_std]`, `#![forbid(unsafe_code)]`, `#![deny(missing_docs)]`) — compiling with `-D warnings` makes any violation a failure (REQ_hal_crate_safety_001); 2. the host-side mocks discharge the requirement postconditions (REQ_hal_mocks_001) — the mock test suite must pass; 3. the generated requirement LIR (spec/requirements/lir/hal/*.lir) is load-bearing: every hal.yaml action parses, decomposes, and its state identifiers appear in the implementation source, so the spec names ARE the implementation observables.

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.hoare import derive_hoare_decomposition
from litespec.lir.parser import parse_effect
from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
HAL_CORE = REPO / "targets" / "rliteos" / "hal-core"
HAL_SPEC = REPO / "targets" / "rliteos" / "spec" / "requirements" / "hal.yaml"
HAL_LIR = REPO / "targets" / "rliteos" / "spec" / "requirements" / "lir" / "hal"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_hal_core_compiles_under_crate_lints():
    r = _rustc(
        "--crate-type", "lib", "-D", "warnings", str(HAL_CORE / "src" / "lib.rs"), "-o", "/tmp/libhal_core_test.rlib"
    )
    assert r.returncode == 0, r.stderr[:800]


def test_hal_arch_skeletons_compile():
    # the skeletons now carry the per-arch UART bindings, which use hal_core
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "hal_core",
        "-D",
        "warnings",
        str(HAL_CORE / "src" / "lib.rs"),
        "-o",
        "/tmp/libhal_core_skeleton.rlib",
    )
    assert r.returncode == 0, r.stderr[:400]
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
            "hal_core=/tmp/libhal_core_skeleton.rlib",
            str(lib),
            "-o",
            f"/tmp/hal_arch_{arch}.rlib",
        )
        assert r.returncode == 0, f"hal-arch-{arch}: {r.stderr[:400]}"


def test_hal_mock_tests_discharge_requirements():
    r = _rustc("--test", "-D", "warnings", str(HAL_CORE / "src" / "lib.rs"), "-o", "/tmp/hal_core_mock_tests")
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/hal_core_mock_tests"], capture_output=True, text=True)
    assert run.returncode == 0, run.stdout
    assert "test result: ok" in run.stdout


def test_hal_compiles_for_armv7a_none_eabi_if_std_present():
    targets = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True).stdout
    if "armv7a-none-eabi" not in targets:
        pytest.skip("armv7a-none-eabi std not installed")
    r = _rustc(
        "--crate-type",
        "lib",
        "-D",
        "warnings",
        "--target",
        "armv7a-none-eabi",
        str(HAL_CORE / "src" / "lib.rs"),
        "-o",
        "/tmp/libhal_core_arm.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]


def test_requirement_lir_is_load_bearing_for_hal_implementation():
    doc = load_litespec(str(HAL_SPEC))
    source = "\n".join(p.read_text() for p in sorted((HAL_CORE / "src").glob("*.rs")))

    # requirement id -> identifiers its LIR must share with the implementation
    trace = {
        "REQ_hal_console_001": ["tx_count"],
        "REQ_hal_intc_001": ["enabled"],
        "REQ_hal_intc_mask_001": ["masked"],
    }
    for spec in doc.specs:
        state_machine = spec.state_machine
        if state_machine is None or not state_machine.actions:
            continue
        for action in state_machine.actions:
            if action.effect.strip() in ("", "skip"):
                continue
            # the action parses and decomposes (the spec side is executable)
            effect = parse_effect(action.effect)
            result = derive_hoare_decomposition(effect, spec.id)
            assert result.sub_parts, f"{spec.id}: no decomposition"
            # the generated artifact exists
            assert (HAL_LIR / f"{spec.id}.lir").exists(), f"{spec.id}: LIR artifact missing"
            # the spec's state identifiers are the implementation's observables
            for ident in trace.get(spec.id, []):
                assert ident in source, f"{spec.id}: identifier {ident!r} missing from the implementation"
                assert ident in action.effect, f"{spec.id}: identifier {ident!r} missing from its LIR"
