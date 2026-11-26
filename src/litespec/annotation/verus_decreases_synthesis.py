# src/litespec/annotation/verus_decreases_synthesis.py
#
# Verus ``decreases`` synthesis from loop variants.

from __future__ import annotations

from litespec.schema.loop_analysis import LoopAnalysis


def synthesize_decreases(loops: list[LoopAnalysis]) -> list[str]:
    """Emit Verus ``decreases`` clauses from loop variants."""
    out: list[str] = []
    for loop in loops:
        if loop.variant is not None:
            out.append(f"decreases {loop.variant.expr}")
    return out
