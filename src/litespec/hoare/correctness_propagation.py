# src/litespec/hoare/correctness_propagation.py
#
# Correctness-kind propagation.

from __future__ import annotations


def correctness_of_rule(rule: str, child_correctness: list[str]) -> str:
    """Bottom-up correctness for a fragment with the given rule."""
    if rule in ("assign", "skip", "return"):
        return "total"
    if rule == "call":
        return "partial"
    if rule in ("seq", "if", "let", "while", "consequence", "quant_forall", "quant_exists_finite", "choice"):
        if child_correctness and all(c == "total" for c in child_correctness):
            return "total"
    return "partial"
