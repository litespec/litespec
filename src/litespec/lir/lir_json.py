# src/litespec/lir/lir_json.py
#
# Deterministic JSON serialization for the LIR AST (format ``litespec-lir/1``). Unlike ``render_expr`` (a Python-repr debug form), this codec is a real serialization: every AST node round-trips through it, unknown node kinds fail loudly, and the byte output is canonical (``json.dumps(..., sort_keys=True)``) so dumped artifacts can be hashed and drift-checked in CI.

from __future__ import annotations

import json

from litespec.lir.effect_expr_ast import (
    AddrOf,
    Assign,
    BinOp,
    BoolLit,
    BreakLabel,
    Call,
    CallEffect,
    Choice,
    Compare,
    Conditional,
    Deref,
    DoWhile,
    EffectExpr,
    Expr,
    ExprStmt,
    Field,
    ForC,
    ForRange,
    Guard,
    Index,
    IntLit,
    Iterator,
    LabeledBlock,
    Let,
    Not,
    Quantified,
    Return,
    Sequence,
    SetUpdate,
    Skip,
    Ternary,
    Var,
    While,
)

FORMAT = "litespec-lir/1"

# node-name → constructor key: fixed emission order is irrelevant for the byte
# form (sort_keys=True), but keeps the documents readable.
_EXPR_FIELDS: dict[str, tuple[str, ...]] = {
    "BoolLit": ("value",),
    "IntLit": ("value",),
    "Var": ("name",),
    "Call": ("name", "args"),
    "BinOp": ("op", "left", "right"),
    "Not": ("operand",),
    "Compare": ("op", "left", "right"),
    "Field": ("base", "name"),
    "Deref": ("ptr",),
    "AddrOf": ("target",),
    "Index": ("base", "index"),
    "Ternary": ("cond", "then", "else_"),
}

_EFFECT_FIELDS: dict[str, tuple[str, ...]] = {
    "ExprStmt": ("expr",),
    "Assign": ("target", "expr"),
    "SetUpdate": ("target", "source", "removed", "added"),
    "Skip": (),
    "Conditional": ("cond", "then", "else_"),
    "Let": ("name", "type", "value", "body"),
    "Quantified": ("quantifier", "name", "type", "domain", "body"),
    "Choice": ("name", "type", "domain", "body"),
    "Sequence": ("items",),
    "While": ("cond", "body"),
    "ForRange": ("name", "type", "iterable", "body"),
    "ForC": ("name", "type", "init", "guard", "step", "body"),
    "DoWhile": ("body", "cond"),
    "LabeledBlock": ("name", "body"),
    "BreakLabel": ("name",),
    "Iterator": ("name", "type", "iterable", "body"),
    "CallEffect": ("name", "args"),
    "Guard": ("cond",),
    "Return": ("expr",),
}


def _expr_to_json(e: Expr) -> dict:
    name = type(e).__name__
    if name not in _EXPR_FIELDS:
        raise ValueError(f"lir_json: unknown expression node {name!r}")
    out: dict = {"node": name}
    for field in _EXPR_FIELDS[name]:
        value = getattr(e, field)
        if isinstance(value, Expr):
            value = _expr_to_json(value)
        elif isinstance(value, tuple):
            value = [_expr_to_json(item) for item in value]
        out[field] = value
    return out


def _effect_to_json(e: EffectExpr) -> dict:
    name = type(e).__name__
    if name not in _EFFECT_FIELDS:
        raise ValueError(f"lir_json: unknown effect node {name!r}")
    out: dict = {"node": name}
    for field in _EFFECT_FIELDS[name]:
        value = getattr(e, field)
        if isinstance(value, (Expr, EffectExpr)):
            value = _expr_to_json(value) if isinstance(value, Expr) else _effect_to_json(value)
        elif isinstance(value, tuple):
            value = [(_expr_to_json(item) if isinstance(item, Expr) else _effect_to_json(item)) for item in value]
        out[field] = value
    return out


def _expr_from_json(d: dict) -> Expr:
    name = d["node"]
    fields = _EXPR_FIELDS.get(name)
    if fields is None:
        raise ValueError(f"lir_json: unknown expression node {name!r}")
    kwargs = {f: d[f] for f in fields}
    for f in ("args",):
        if f in kwargs and kwargs[f] is not None:
            kwargs[f] = tuple(_expr_from_json(item) for item in kwargs[f])
    for f in ("operand", "left", "right", "base", "ptr", "target", "index", "cond", "then", "else_"):
        if kwargs.get(f) is not None:
            kwargs[f] = _expr_from_json(kwargs[f])
    return _EXPR_CLASSES[name](**kwargs)


def _effect_from_json(d: dict) -> EffectExpr:
    name = d["node"]
    fields = _EFFECT_FIELDS.get(name)
    if fields is None:
        raise ValueError(f"lir_json: unknown effect node {name!r}")
    kwargs = {f: d[f] for f in fields}
    for f in (
        "expr",
        "target",
        "removed",
        "added",
        "cond",
        "then",
        "else_",
        "value",
        "body",
        "iterable",
        "init",
        "guard",
        "step",
    ):
        v = kwargs.get(f)
        if v is None:
            continue
        if isinstance(v, dict):
            kwargs[f] = _expr_from_json(v) if v["node"] in _EXPR_FIELDS else _effect_from_json(v)
        elif isinstance(v, list):
            kwargs[f] = tuple(_expr_from_json(x) if x["node"] in _EXPR_FIELDS else _effect_from_json(x) for x in v)
    if "items" in kwargs:
        kwargs["items"] = tuple(_effect_from_json(item) for item in kwargs["items"])
    if "args" in kwargs and kwargs["args"] is not None:
        kwargs["args"] = tuple(_expr_from_json(a) for a in kwargs["args"])
    return _EFFECT_CLASSES[name](**kwargs)


_EXPR_CLASSES: dict[str, type[Expr]] = {
    "BoolLit": BoolLit,
    "IntLit": IntLit,
    "Var": Var,
    "Call": Call,
    "BinOp": BinOp,
    "Not": Not,
    "Compare": Compare,
    "Field": Field,
    "Deref": Deref,
    "AddrOf": AddrOf,
    "Index": Index,
    "Ternary": Ternary,
}

_EFFECT_CLASSES: dict[str, type[EffectExpr]] = {
    "ExprStmt": ExprStmt,
    "Assign": Assign,
    "SetUpdate": SetUpdate,
    "Skip": Skip,
    "Conditional": Conditional,
    "Let": Let,
    "Quantified": Quantified,
    "Choice": Choice,
    "Sequence": Sequence,
    "While": While,
    "ForRange": ForRange,
    "ForC": ForC,
    "DoWhile": DoWhile,
    "LabeledBlock": LabeledBlock,
    "BreakLabel": BreakLabel,
    "Iterator": Iterator,
    "CallEffect": CallEffect,
    "Guard": Guard,
    "Return": Return,
}


def effect_to_json(effect: EffectExpr) -> dict:
    """Serialize an ``EffectExpr`` AST to a JSON-compatible dict."""
    return _effect_to_json(effect)


def effect_from_json(data: dict) -> EffectExpr:
    """Reconstruct an ``EffectExpr`` AST from ``effect_to_json`` output."""
    if not isinstance(data, dict) or "node" not in data:
        raise ValueError("lir_json: effect JSON must be a dict with a 'node' key")
    return _effect_from_json(data)


def dumps_effect(effect: EffectExpr, *, indent: int = 2) -> str:
    """Canonical (sorted-key) JSON text for an effect AST."""
    return json.dumps(effect_to_json(effect), indent=indent, sort_keys=True) + "\n"


def loads_effect(text: str) -> EffectExpr:
    """Parse ``dumps_effect`` text back into an ``EffectExpr``."""
    return effect_from_json(json.loads(text))
