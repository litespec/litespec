# src/litespec/lir/requirement_lir.py
#
# Generate LIR artifacts from requirement specifications. Each ``SpecRecord`` that carries a ``state_machine`` with LIR action text gets a deterministic ``litespec-lir/1`` artifact (``kind: requirement``) — the design-level LIR spec that the future ``verify-spec`` seam will compare against extracted implementation LIR. Contract-only records have no operational LIR and are reported as such (not synthesized).

from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path

from litespec.lir.lir_json import FORMAT, effect_to_json
from litespec.lir.parser import parse_effect
from litespec.serialization.loader import load_litespec

REQUIREMENT_LIR_KIND = "requirement"


@dataclass
class RequirementLirResult:
    module: str
    requirement: str
    status: str  # "ok" | "no_lir" | "error"
    path: Path | None = None
    detail: str = ""


def requirement_lir_document(module: str, spec, action) -> dict:
    """Build the deterministic requirement-LIR document for one action."""
    effect = parse_effect(action.effect)
    state_machine = spec.state_machine
    return {
        "format": FORMAT,
        "kind": REQUIREMENT_LIR_KIND,
        "module": module,
        "requirement": spec.id,
        "title": spec.title,
        "state_variables": [
            {"name": v.name, "type": v.type, "description": v.description}
            for v in (state_machine.state_variables if state_machine else [])
        ],
        "action": {"name": action.name, "trigger": action.trigger, "context": action.context},
        "effect": effect_to_json(effect),
        "source": {"file": spec.source.file},
    }


def dumps_requirement_lir(module: str, spec, action) -> str:
    return json.dumps(requirement_lir_document(module, spec, action), indent=2, sort_keys=True) + "\n"


def generate_requirement_lir(spec_dir: Path, out_dir: Path | None = None) -> list[RequirementLirResult]:
    """Generate ``<out_dir>/<module>/<requirement>.lir`` for every requirement action.

    Deterministic (sorted keys, no timestamps); re-generation is byte-identical.
    Returns one result per SpecRecord.
    """
    req_dir = spec_dir / "requirements"
    out_dir = out_dir or (req_dir / "lir")
    results: list[RequirementLirResult] = []
    for yaml_path in sorted(req_dir.glob("*.yaml")):
        doc = load_litespec(str(yaml_path))
        module = yaml_path.stem
        for spec in doc.specs:
            state_machine = spec.state_machine
            if state_machine is None or not state_machine.actions:
                results.append(
                    RequirementLirResult(
                        module=module, requirement=spec.id, status="no_lir", detail="contract-only record"
                    )
                )
                continue
            for action in state_machine.actions:
                target = out_dir / module / f"{spec.id}.lir"
                try:
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_text(dumps_requirement_lir(module, spec, action), encoding="utf-8")
                    results.append(RequirementLirResult(module=module, requirement=spec.id, status="ok", path=target))
                except (ValueError, OSError) as exc:  # parse or write failures — report, don't crash the batch
                    results.append(
                        RequirementLirResult(module=module, requirement=spec.id, status="error", detail=str(exc))
                    )
    return results
