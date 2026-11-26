# src/litespec/extraction/translation_validator.py
#
# Translation validator: basic LIR sanity checks on extracted functions.

from __future__ import annotations

from litespec.extraction.c_to_lir import ExtractedFunction
from litespec.lir.effect_expr_ast import Call, CallEffect, EffectExpr, Expr


def _callees(node: Expr | EffectExpr) -> set[str]:
    """Collect callee names from the effect tree (they are not free variables)."""
    names: set[str] = set()
    if isinstance(node, Call):
        names.add(node.name)
        for a in node.args:
            names |= _callees(a)
        return names
    if isinstance(node, CallEffect):
        names.add(node.name)
        for a in node.args:
            names |= _callees(a)
        return names
    if isinstance(node, (Expr, EffectExpr)):
        for value in vars(node).values():
            if isinstance(value, (Expr, EffectExpr)):
                names |= _callees(value)
            elif isinstance(value, tuple):
                for item in value:
                    if isinstance(item, (Expr, EffectExpr)):
                        names |= _callees(item)
    return names


def validate_translation(fn: ExtractedFunction) -> list[str]:
    """Return a list of validation errors (empty means valid)."""
    errors: list[str] = []
    declared = {name for name, _ in fn.state_vars} | {name for name, _ in fn.parameters}
    free = fn.effect.fv()
    # Callee names participate in fv() by design but are not variable references,
    # and ``__*`` names are the extractor's own desugaring markers (break/goto/…).
    free -= _callees(fn.effect)
    undeclared = {v for v in free if not v.startswith("__") and v.split(".")[0] not in declared}
    if undeclared:
        errors.append(f"undeclared free variables: {sorted(undeclared)}")
    if not fn.state_vars and not fn.parameters:
        errors.append("no state variables or parameters declared")
    return errors
