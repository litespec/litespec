# tests/integration/test_process_lir_isir.py
#
# process/thread requirement-LIR ISIR discharge: the thread model, the
# priority scheduler, and the crash-safe recycle contracts hold real
# obligations under the strict ACL2 gate.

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
SPEC = TARGET / "spec" / "requirements" / "process_thread.yaml"
ISIR_DIR = TARGET / "spec" / "process_lir"
NAMES = ("REQ_pt_thread_model_001", "REQ_pt_sched_001", "REQ_pt_recycle_001")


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
    assert set(emitted) == set(NAMES)
    for name, text in emitted.items():
        artifact = ISIR_DIR / f"{name}.isir"
        assert artifact.exists(), f"{artifact} not committed"
        assert artifact.read_text(encoding="utf-8") == text, f"{name} drifted"


def test_strict_gate_holds_with_real_obligations():
    for name in NAMES:
        artifact = ISIR_DIR / f"{name}.isir"
        r = subprocess.run(
            ["python", "-m", "litespec", "verify-isir", str(artifact), "--no-llm"],
            capture_output=True,
            text=True,
            timeout=900,
        )
        output = r.stdout + r.stderr
        assert r.returncode == 0, output[-500:]
        assert "No proof obligations" not in output, name
        assert "All properties hold" in output, name
