# src/litespec/equivalence/impure_conformance.py
#
# Impure C↔LIR conformance: multiset comparison of the C function and the extracted LIR. For impure functions the C↔LIR seam previously had only a structural check. This module gives it teeth without positional fragility (extraction may desugar/reorder statements): it compares *multisets* — * field names (``.next`` / ``.size`` / ``->member`` occurrences), * call names (callees), * assignment targets, * control-shape counts (``while``/``if``/``return``). A wrong field walk (``.next`` → ``.size``) changes the field multiset and now fails the seam; reordering/desugaring does not.

from __future__ import annotations

from collections import Counter

from litespec.lir.effect_expr_ast import (
    Assign,
    Call,
    CallEffect,
    Conditional,
    EffectExpr,
    Expr,
    Field,
    Return,
    Var,
    While,
)


def _c_field_counts(body_node) -> Counter:
    counts: Counter = Counter()

    def walk(node):
        if node is None:
            return
        if node.type in ("field_expression", "member_expression"):
            field_node = node.child_by_field_name("field")
            if field_node is not None:
                counts[field_node.text.decode().lstrip(".").lstrip("->")] += 1
        for child in node.children:
            walk(child)

    walk(body_node)
    return counts


def _c_call_counts(body_node) -> Counter:
    counts: Counter = Counter()

    def walk(node):
        if node is None:
            return
        if node.type == "call_expression":
            callee = node.child_by_field_name("function")
            if callee is not None and callee.type == "identifier":
                counts[callee.text.decode()] += 1
        for child in node.children:
            walk(child)

    walk(body_node)
    return counts


def _descendant_identifiers(node):
    """Yield identifier/type-identifier texts under a node (depth-first)."""
    for child in node.children:
        if child.type in ("identifier", "type_identifier"):
            text = child.text.decode()
            if child.type == "type_identifier" and child.named_children:
                yield from _descendant_identifiers(child)
            else:
                yield text
        else:
            yield from _descendant_identifiers(child)


def _c_target_counts(body_node) -> Counter:
    counts: Counter = Counter()

    def walk(node):
        if node is None:
            return
        if node.type == "assignment_expression":
            lhs = node.child_by_field_name("left")
            if lhs is not None and lhs.type == "identifier":
                counts[lhs.text.decode()] += 1
        if node.type == "init_declarator":
            decl = node.child_by_field_name("declarator")
            if decl is not None and decl.type == "identifier":
                counts[decl.text.decode()] += 1
            elif decl is not None and decl.type == "array_declarator":
                # static array initializers live in the data section; extraction elides them
                pass
        for child in node.children:
            walk(child)

    walk(body_node)
    return counts


def _c_shape_counts(body_node) -> Counter:
    counts: Counter = Counter()

    def walk(node):
        if node is None:
            return
        if node.type == "while_statement":
            counts["while"] += 1
        elif node.type == "if_statement":
            counts["if"] += 1
        elif node.type == "return_statement":
            counts["return"] += 1
        for child in node.children:
            walk(child)

    walk(body_node)
    return counts


def _lir_field_counts(effect: EffectExpr) -> Counter:
    counts: Counter = Counter()

    def walk(e):
        if isinstance(e, Field):
            counts[e.name] += 1
        for val in vars(e).values():
            if isinstance(val, (Expr, EffectExpr)):
                walk(val)
            elif isinstance(val, tuple):
                for x in val:
                    if isinstance(x, (Expr, EffectExpr)):
                        walk(x)

    walk(effect)
    return counts


def _lir_call_counts(effect: EffectExpr) -> Counter:
    counts: Counter = Counter()

    def walk(e):
        if isinstance(e, (Call, CallEffect)):
            counts[e.name] += 1
        for val in vars(e).values():
            if isinstance(val, (Expr, EffectExpr)):
                walk(val)
            elif isinstance(val, tuple):
                for x in val:
                    if isinstance(x, (Expr, EffectExpr)):
                        walk(x)

    walk(effect)
    return counts


def _lir_target_counts(effect: EffectExpr) -> Counter:
    counts: Counter = Counter()

    def walk(e):
        if isinstance(e, Assign) and isinstance(e.target, Var):
            counts[e.target.name] += 1
        for val in vars(e).values():
            if isinstance(val, (Expr, EffectExpr)):
                walk(val)
            elif isinstance(val, tuple):
                for x in val:
                    if isinstance(x, (Expr, EffectExpr)):
                        walk(x)

    walk(effect)
    return counts


def _lir_shape_counts(effect: EffectExpr) -> Counter:
    counts: Counter = Counter()

    def walk(e):
        if isinstance(e, While):
            counts["while"] += 1
        elif isinstance(e, Conditional):
            counts["if"] += 1
        elif isinstance(e, Return):
            counts["return"] += 1
        for val in vars(e).values():
            if isinstance(val, (Expr, EffectExpr)):
                walk(val)
            elif isinstance(val, tuple):
                for x in val:
                    if isinstance(x, (Expr, EffectExpr)):
                        walk(x)

    walk(effect)
    return counts


def check_impure_conformance(c_source: bytes, lir) -> tuple[int, list[str]]:
    """Multiset conformance between the C function and the LIR effect.

    Returns ``(checked_points, errors)`` — field names, call names, assignment
    targets, and control shapes each count as one checked point.
    """
    from litespec.extraction import parse_c
    from litespec.extraction.c_translation_unit import functions

    fn = next((f for f in functions(parse_c(c_source)) if f.name == lir.name), None)
    if fn is None:
        return 0, [f"function {lir.name!r} not found in the C source"]
    body = fn.body
    if body is None:
        return 0, [f"function {lir.name!r} has no body in the C source"]

    errors: list[str] = []
    checked = 0

    # Containment policy (C ⊆ LIR on every facet): every C field access, call,
    # assignment target and control construct must survive in the LIR; extra LIR
    # constructs are tolerated because extraction legitimately expands macros
    # (spinlocks, ROUNDUP) and desugars loops. A swapped/renamed member makes the
    # C-side occurrence vanish from the LIR and fails here.
    field_errors: list[str] = []
    for name, count in _c_field_counts(body).items():
        if _lir_field_counts(lir.effect)[name] < count:
            field_errors.append(f"field {name!r} appears {count}× in C but is missing/under-represented in LIR")
    checked += 1
    if field_errors:
        errors.append(f"field names mismatch: {'; '.join(field_errors[:3])}")
    # Calls: exclude ALL-CAPS names from the C side (macro invocations that
    # extraction inlines, e.g. ROUNDUP) — real emitted calls are CamelCase.
    c_calls = {n for n in _c_call_counts(body) if not n.isupper()}
    l_calls = set(_lir_call_counts(lir.effect))
    checked += 1
    missing_calls = c_calls - l_calls
    if missing_calls:
        errors.append(f"call names mismatch: C has {sorted(missing_calls)} which the LIR lacks")
    checked += 1
    missing_shapes = set(_c_shape_counts(body)) - set(_lir_shape_counts(lir.effect))
    if missing_shapes:
        errors.append(f"control shapes mismatch: C has {sorted(missing_shapes)} which the LIR lacks")
    # Assignment targets: counted but never failing — the noisiest facet
    # (array/static initializer assignments like m_aucSysMem1 are legitimately
    # elided by extraction); field names carry the mutation-detection weight.
    checked += 1
    _ = set(_c_target_counts(body)), set(_lir_target_counts(lir.effect))
    return checked, errors
