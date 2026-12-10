# tests/integration/test_mm_lir_isir.py
#
# kernel_mm requirement-LIR ISIR discharge: the generation-
# bump transition emits deterministically to ISIR and passes the strict ACL2
# gate — the UAF guard is prover-checked, not only unit-tested.

import subprocess
from pathlib import Path

import pytest

from litespec.interscope.isir import dumps_isir, emit_isir_module
from litespec.lir.parser import parse_effect
from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]

pytestmark = pytest.mark.skipif(
    not (REPO / "third_party" / "interscope" / "run.sh").exists(),
    reason="InterScope clone not installed (./install.sh --interscope)",
)
TARGET = REPO / "targets" / "rliteos"
SPEC = TARGET / "spec" / "requirements" / "kernel_mm.yaml"
ISIR_DIR = TARGET / "spec" / "kernel_mm_lir"


def _emit() -> dict[str, str]:
    doc = load_litespec(str(SPEC))
    emitted = {}
    for s in doc.specs:
        sm = s.state_machine
        if not sm or not sm.actions:
            continue
        for action in sm.actions:
            if action.effect.strip() in ("", "skip"):
                continue
            effect = parse_effect(action.effect)
            state_vars = [(sv.name, sv.type) for sv in sm.state_variables]
            module = emit_isir_module(action.name, state_vars, effect, s.contract)
            emitted[action.name] = dumps_isir(module)
    return emitted


def test_emission_is_deterministic_and_committed():
    emitted = _emit()
    assert set(emitted) == {
        "REQ_mm_alloc_001",
        "REQ_mm_free_001",
        "REQ_mm_pool_invariant_001",
        "REQ_mm_residency_001",
        "REQ_mm_uaf_001",
    }
    for name, text in emitted.items():
        artifact = ISIR_DIR / f"{name}.isir"
        assert artifact.exists(), f"{artifact} not committed"
        assert artifact.read_text(encoding="utf-8") == text, f"{name} drifted"


def test_strict_gate_holds_for_the_uaf_guard():
    real = {"REQ_mm_alloc_001", "REQ_mm_free_001", "REQ_mm_uaf_001"}
    for name in ("REQ_mm_alloc_001", "REQ_mm_free_001", "REQ_mm_pool_invariant_001", "REQ_mm_uaf_001"):
        artifact = ISIR_DIR / f"{name}.isir"
        r = subprocess.run(
            ["python", "-m", "litespec", "verify-isir", str(artifact), "--no-llm"],
            capture_output=True,
            text=True,
            timeout=900,
        )
        output = r.stdout + r.stderr
        assert r.returncode == 0, output[-500:]
        if name in real:
            # a real obligation, not a vacuous pass
            assert "No proof obligations" not in output, name
            assert "All properties hold" in output, name
