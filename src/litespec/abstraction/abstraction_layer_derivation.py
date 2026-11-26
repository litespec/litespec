# src/litespec/abstraction/abstraction_layer_derivation.py
#
# Implementation module for abstraction_layer_derivation.

from __future__ import annotations

from litespec.schema.abstraction_block import AbstractionLayer

_LAYERS: tuple[tuple[str, str, str], ...] = (
    ("A1", "State-space correspondence", "Σ_LIR → Σ_ISIR mapping is a total function"),
    ("A2", "Type coherence", "TypeExpr maps coherently under α"),
    ("A3", "Observable preservation", "Observables are preserved under α"),
    ("A4", "Transition correspondence", "Each LIR step maps to ≥1 ISIR step"),
    ("A5", "Stutter encoding", "Stuttering steps are encoded via a tagged union"),
    ("A6", "Rank witness", "A decreasing measure discharges termination"),
    ("A7", "Refinement composition", "α composes with lower-level refinements"),
    ("A8", "Totality", "α is total on Σ_LIR"),
)


def abstraction_layers() -> list[AbstractionLayer]:
    """Return the A1–A8 abstraction layers (all derived)."""
    return [
        AbstractionLayer(
            id=layer_id,
            name=name,
            derived=True,
            derivation=derivation,
            soundness="Discharged by the abstraction checks.",
        )
        for layer_id, name, derivation in _LAYERS
    ]


def abstraction_layer(layer_id: str) -> AbstractionLayer:
    for layer in abstraction_layers():
        if layer.id == layer_id:
            return layer
    raise KeyError(layer_id)
