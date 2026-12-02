# tests/integration/test_rhfs_lir_isir.py
#
# RHFS requirement-LIR ISIR discharge (REQ_rhfs_litespec_001): the quorum, COW
# and typestate actions emit deterministically to ISIR and pass the strict
# ACL2 gate.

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
SPEC = TARGET / "spec" / "requirements" / "rhfs.yaml"
ISIR_DIR = TARGET / "spec" / "rhfs_lir"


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
        "REQ_rhfs_quorum_001",
        "REQ_rhfs_quorum_002",
        "REQ_rhfs_typestate_001",
        "REQ_rhfs_block_001",
    }
    for name, text in emitted.items():
        committed = (ISIR_DIR / f"{name}.isir").read_text()
        assert committed == text, f"{name}: re-emission drifted from the committed artifact"


def test_rhfs_requirement_isir_passes_the_strict_acl2_gate():
    for isir in sorted(ISIR_DIR.glob("*.isir")):
        r = subprocess.run(
            ["python", "-m", "litespec", "verify-isir", str(isir), "--no-llm"],
            capture_output=True,
            text=True,
            timeout=600,
        )
        assert r.returncode == 0, f"{isir.name}: {r.stdout[-400:]}{r.stderr[-400:]}"
        assert "All properties hold" in r.stdout, isir.name
