# tests/unit/test_requirements.py
#
# Requirement specifications in targets/rliteos/spec/requirements/*.yaml. Uniform requirement format: each file is a full LiteSpec document (the same format `validate`/`conformance`/`decompose` consume), authored directly — no conversion step, no drift. These tests pin that every requirement document in the folder loads, validates, and feeds the pipeline machinery.

from pathlib import Path

import pytest

from litespec.cli.conformance_command import conformance_command
from litespec.serialization import load_litespec

REQ_DIR = Path(__file__).resolve().parents[2] / "targets" / "rliteos" / "spec" / "requirements"


def _docs():
    if not REQ_DIR.is_dir():
        pytest.skip("no requirements folder")
    return sorted(REQ_DIR.glob("*.yaml"))


@pytest.mark.parametrize("path", [p for p in _docs()] or [REQ_DIR / "none.yaml"])
def test_every_requirement_document_loads(path):
    if not path.exists():
        pytest.skip("no requirements folder")
    doc = load_litespec(str(path))
    assert doc.specs, f"{path.name} has no specs"


@pytest.mark.parametrize("path", [p for p in _docs()] or [REQ_DIR / "none.yaml"])
def test_every_requirement_document_passes_conformance(path):
    if not path.exists():
        pytest.skip("no requirements folder")
    assert conformance_command([str(path)]) == 0


def test_driver_documents_cover_the_driver_domains():
    names = {p.stem for p in _docs()}
    if not names:
        pytest.skip("no requirements folder")
    assert {"drivers_uart", "drivers_timer", "drivers_intc"} <= names


def test_driver_lir_actions_decompose():
    uart = REQ_DIR / "drivers_uart.yaml"
    if not uart.exists():
        pytest.skip("no drivers_uart requirements")
    from litespec.cli.decompose_command import decompose_command

    assert decompose_command([str(uart)]) == 0


def test_requirement_lir_generation(tmp_path):
    import shutil

    from litespec.lir.lir_json import effect_from_json
    from litespec.lir.requirement_lir import generate_requirement_lir

    shutil.copytree(REQ_DIR, tmp_path / "requirements", dirs_exist_ok=True)
    results = generate_requirement_lir(tmp_path)
    errors = [r for r in results if r.status == "error"]
    assert not errors, [(r.module, r.requirement, r.detail) for r in errors]
    assert any(r.status == "ok" for r in results)
    assert any(r.status == "no_lir" for r in results)

    # every generated artifact round-trips through the JSON codec
    for r in results:
        if r.status != "ok":
            continue
        doc = __import__("json").loads(r.path.read_text())
        assert doc["format"] == "litespec-lir/1"
        assert doc["kind"] == "requirement"
        # effect AST re-parses (the embedded effect text is equivalent)
        assert effect_from_json(doc["effect"]) is not None

    # re-generation is byte-identical
    before = {r.path.relative_to(tmp_path): r.path.read_bytes() for r in results if r.status == "ok"}
    generate_requirement_lir(tmp_path)
    for rel, data in before.items():
        assert (tmp_path / rel).read_bytes() == data
