# tests/integration/test_driver_domain.py
#
# Driver-domain registry conformance (driver_domain.yaml). The driver domain is implemented as targets/rliteos/driver_domain (a no_std registry crate). These tests pin: 1. the crate compiles with `-D warnings`; 2. domain_test.rs discharges the probe/dependency/lifecycle requirements (4 tests: probe argmax, stale-generation commits, order-independent dependency wakeups, children-first exclusive teardown); 3. the boundary rule holds statically: the domain sources carry no MMIO/DMA/ IRQ/firmware address metadata (no `0x` literals, no register names); 4. the spec's contract-only records honestly generate no LIR artifacts (the operational LIR for the domain is the Rust test suite itself).

import re
import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.lir.requirement_lir import generate_requirement_lir
from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
DOMAIN = REPO / "targets" / "rliteos" / "driver_domain"
SPEC = REPO / "targets" / "rliteos" / "spec" / "requirements" / "driver_domain.yaml"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_domain_crate_compiles():
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "driver_domain",
        "-D",
        "warnings",
        str(DOMAIN / "src" / "lib.rs"),
        "-o",
        "/tmp/libdriver_domain_test.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]


def test_domain_tests_discharge_requirements():
    r = _rustc(
        "--test",
        "-D",
        "warnings",
        "--extern",
        "driver_domain=/tmp/libdriver_domain_test.rlib",
        str(DOMAIN / "domain_test.rs"),
        "-o",
        "/tmp/domain_test",
    )
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/domain_test"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout
    assert "test result: ok. 4 passed" in run.stdout


def test_boundary_rule_holds_statically():
    # REQ_dd_boundary_001: no MMIO/DMA/IRQ/firmware metadata in the domain.
    sources = "\n".join(p.read_text() for p in sorted((DOMAIN / "src").glob("*.rs")))
    assert not re.search(r"0x[0-9a-fA-F]+", sources), "address literal in the domain crate"
    for line in sources.splitlines():
        if re.search(r"mmio|irq|firmware", line, re.IGNORECASE):
            assert line.strip().startswith("//"), f"metadata term in code line: {line.strip()[:60]}"


def test_domain_spec_records_are_contract_only():
    doc = load_litespec(str(SPEC))
    assert len(doc.specs) == 7
    for spec in doc.specs:
        assert spec.state_machine is None or not spec.state_machine.actions, (
            f"{spec.id}: domain records stay contract-only"
        )
    # the generator reports them honestly as no_lir
    results = generate_requirement_lir(REPO / "targets" / "rliteos" / "spec")
    domain_results = [r for r in results if r.module == "driver_domain"]
    assert domain_results and all(r.status == "no_lir" for r in domain_results)
