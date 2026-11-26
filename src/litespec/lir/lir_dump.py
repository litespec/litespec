# src/litespec/lir/lir_dump.py
#
# LIR artifact dump ("litespec-lir/1") — written next to generated artifacts. The dump is the auditable intermediate evidence of the C → LIR step: function signature, the extraction context (word width, type model, source provenance), and the full ``EffectExpr`` AST via the deterministic ``lir_json`` codec.

from __future__ import annotations

import hashlib
import json
from pathlib import Path

from litespec.extraction.c_to_lir import ExtractedFunction
from litespec.lir.lir_json import FORMAT, effect_to_json

MANIFEST_FORMAT = "litespec-lir-manifest/1"


def dump_lir(
    fn: ExtractedFunction,
    *,
    word_bits: int,
    type_model: str,
    source_file: str = "",
    source_commit: str = "",
    target: str | None = None,
) -> dict:
    """Build the deterministic LIR dump document for an extracted function."""
    document: dict = {
        "format": FORMAT,
        "function": fn.name,
        "word_bits": word_bits,
        "type_model": type_model,
        "return_type": fn.return_type,
        "parameters": [list(p) for p in fn.parameters],
        "state_vars": [list(s) for s in fn.state_vars],
        "effect": effect_to_json(fn.effect),
        "source": {"file": source_file, "commit": source_commit},
    }
    if target:
        document["target"] = target
    return document


def dumps_lir(fn: ExtractedFunction, **kwargs) -> str:
    """Canonical JSON text for a LIR dump (byte-stable across runs)."""
    return json.dumps(dump_lir(fn, **kwargs), indent=2, sort_keys=True) + "\n"


def write_lir_dump(path: Path, fn: ExtractedFunction, **kwargs) -> Path:
    """Write ``<path>`` with the canonical LIR dump; returns the path."""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(dumps_lir(fn, **kwargs), encoding="utf-8")
    return path


def _sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def update_lir_manifest(directory: Path) -> Path:
    """(Re)write ``<directory>/lir-manifest.json`` mapping relpath → SHA-256.

    Sorted by key so re-generation is byte-identical; used by the CI drift
    check and as the anchor for future ``hash_bindings`` cross-checks.
    """
    entries: dict[str, str] = {}
    for path in sorted(directory.rglob("*.lir")):
        entries[path.relative_to(directory).as_posix()] = _sha256(path)
    manifest = directory / "lir-manifest.json"
    manifest.write_text(
        json.dumps({"format": MANIFEST_FORMAT, "files": entries}, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    return manifest
