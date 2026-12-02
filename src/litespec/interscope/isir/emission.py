# src/litespec/interscope/isir/emission.py
#
# ISIR emission: build a ``.isir`` module from LIR constructs.

from __future__ import annotations

from typing import Any

import yaml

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
from litespec.schema.contract_layer import ContractLayer
from litespec.type_mapping import default_type_model

# Word-model flat memory emitted into every module (state ``kind: memory``),
# mirroring the lowering's ``static mut MEM``.
MEM_NAME = "mem"
MEM_DEPTH = 65536

# Operators the InterScope DSL (ACL2/Kōika lowerings) understands. Anything else
# is an unknown operator that InterScope silently skips, so LiteSpec must flag it.
_SUPPORTED_OPS = frozenset(
    {
        "add",
        "sub",
        "mul",
        "div",
        "mod",
        "and",
        "or",
        "not",
        "implies",
        "eq",
        "neq",
        "gt",
        "lt",
        "gte",
        "lte",
        "le",
        "ge",
        "ite",
        "slice",
        "concat",
        "read",
        "write",
        "mem_read",
        "mem_write",
    }
)

# Emission context (state/input name sets) so expressions render against the
# right name space (``(read x)`` for registers, bare name for inputs).
_STATE_NAMES: frozenset[str] = frozenset()
_INPUT_NAMES: frozenset[str] = frozenset()
_CONSTANT_NAMES: frozenset[str] = frozenset()


def set_emission_context(state_names: list[str] | tuple[str, ...], input_names: list[str] | tuple[str, ...]) -> None:
    """Register the module's register names and input names for expression rendering."""
    global _STATE_NAMES, _INPUT_NAMES, _CONSTANT_NAMES
    _STATE_NAMES = frozenset(state_names)
    _INPUT_NAMES = frozenset(input_names)
    _CONSTANT_NAMES = frozenset()


_OP_SYMS = {
    "+": "add",
    "-": "sub",
    "*": "mul",
    "/": "div",
    "%": "mod",
    "and": "and",
    "or": "or",
    "xor": "xor",
    "implies": "implies",
    # Bitwise C operators: the updated InterScope DSL treats and/or/xor as
    # width-aware (logical on booleans, bitwise logand/logior/logxor on word
    # data) and supports logical shifts — so the C ops map to the same heads.
    "&": "and",
    "|": "or",
    "^": "xor",
    ">>": "shr",
    "<<": "shl",
    "<": "lt",
    "<=": "le",
    ">": "gt",
    ">=": "ge",
    "=": "eq",
    "!=": "neq",
}


def isir_type(type_expr: str) -> str:
    """Map a LIR ``TypeExpr`` to an ISIR type string (via the configured type model)."""
    return default_type_model().lir_to_isir_type(type_expr.strip())


def render_isir_expr(expr: Expr) -> str:
    """Render a LIR ``Expr`` as an ISIR S-expression.

    Word-model faithful: ``Var`` reads a register via ``(read x)`` (or a bare
    name for inputs), ``Field``/``Deref``/``Index`` read the flat ``mem`` memory,
    and ``AddrOf`` renders the word address.
    """
    if isinstance(expr, BoolLit):
        return "true" if expr.value else "false"
    if isinstance(expr, IntLit):
        return str(expr.value)
    if isinstance(expr, Var):
        if expr.name in _STATE_NAMES:
            return f"(read {expr.name})"
        # Inputs and declared uninterpreted constants render as bare names;
        # unknown vars keep the (read x) form (flagged by the notes walker).
        if expr.name in _INPUT_NAMES or expr.name in _CONSTANT_NAMES:
            return expr.name
        return f"(read {expr.name})"
    if isinstance(expr, Call):
        # Scalar-typedef casts (e.g. (UINTPTR)x) have identity semantics in the
        # word model — render the operand instead of an uninterpreted call.
        if len(expr.args) == 1 and _is_cast_identity(expr.name):
            return render_isir_expr(expr.args[0])
        return f"({expr.name} {' '.join(render_isir_expr(a) for a in expr.args)})"
    if isinstance(expr, Not):
        return f"(not {render_isir_expr(expr.operand)})"
    if isinstance(expr, Compare):
        op = _OP_SYMS.get(expr.op, expr.op)
        return f"({op} {render_isir_expr(expr.left)} {render_isir_expr(expr.right)})"
    if isinstance(expr, BinOp):
        op = _OP_SYMS.get(expr.op, expr.op)
        return f"({op} {render_isir_expr(expr.left)} {render_isir_expr(expr.right)})"
    if isinstance(expr, Field):
        addr = _addr_of(expr)
        if addr is not None:
            return f"(mem_read {MEM_NAME} {addr})"
        return f"(field {render_isir_expr(expr.base)} {expr.name})"
    if isinstance(expr, Index):
        addr = _addr_of(expr)
        if addr is not None:
            return f"(mem_read {MEM_NAME} {addr})"
        return f"(select {render_isir_expr(expr.base)} {render_isir_expr(expr.index)})"
    if isinstance(expr, Deref):
        return f"(mem_read {MEM_NAME} {render_isir_expr(expr.ptr)})"
    if isinstance(expr, AddrOf):
        addr = _addr_of(expr.target)
        if addr is not None:
            return addr
        return f"(addr {render_isir_expr(expr.target)})"
    if isinstance(expr, Ternary):
        return f"(ite {render_isir_expr(expr.cond)} {render_isir_expr(expr.then)} {render_isir_expr(expr.else_)})"
    return str(expr)


_EMISSION_FIELDS: dict[str, tuple[str, ...]] | None = None
_EMISSION_SCALARS: frozenset[str] | None = None


def _emission_layout():
    """Derive struct field orders + scalar typedef names from the active type model.

    The type model's ``c_typedefs`` carry the C struct definitions; field word
    offsets follow declaration order (1 word per field — the word-addressable
    convention the Rust lowering uses, e.g. ``Block { size, next }`` → 0, 1).
    """
    global _EMISSION_FIELDS, _EMISSION_SCALARS
    if _EMISSION_FIELDS is not None:
        return
    import re

    from litespec.lowering import rust_type_mapping

    tm = rust_type_mapping.current_type_model()
    fields: dict[str, tuple[str, ...]] = {}
    scalars: set[str] = set()
    for name, c_type in getattr(tm, "c_typedefs", {}).items():
        m = re.search(r"struct\s*\{([^}]*)\}\s*;", c_type)
        if m:
            body = m.group(1)
            names: list[str] = []
            for part in body.split(";"):
                part = part.strip()
                if not part:
                    continue
                ident = part.replace("*", " ").replace("[", " ").split()[-1]
                if re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", ident):
                    names.append(ident)
            if names:
                fields[name] = tuple(names)
        else:
            scalars.add(name)
    scalars |= {"UINTPTR", "UINT32", "UINT64", "UINTPTR_T", "uintptr_t"}
    _EMISSION_FIELDS = fields
    _EMISSION_SCALARS = frozenset(scalars)


def _is_cast_identity(name: str) -> bool:
    """True when the call name is a scalar-typedef cast (identity semantics)."""
    _emission_layout()
    return name in (_EMISSION_SCALARS or frozenset())


def _field_offset_of(base: Expr, name: str) -> int | None:
    """Word offset of ``base.name`` (scoped by the base's struct type when known)."""
    from litespec.lowering.effect_expr_to_rust import field_offsets, scoped_field_offsets, var_struct_types

    scoped = scoped_field_offsets()
    if isinstance(base, Var):
        struct_type = var_struct_types().get(base.name)
        if struct_type:
            offset = scoped.get(f"{struct_type}.{name}")
            if offset is not None:
                return offset
    offset = field_offsets().get(name)
    if offset is not None:
        return offset
    scoped_offset = scoped.get(name)
    if scoped_offset is not None:
        return scoped_offset
    # Emission fallback: declaration-order word offset from the type model's
    # struct typedefs (first struct containing the field wins).
    _emission_layout()
    for fields in (_EMISSION_FIELDS or {}).values():
        if name in fields:
            return fields.index(name)
    return None


def _addr_of(expr: Expr) -> str | None:
    """Word address expression for an lvalue, or ``None`` when not representable."""
    from litespec.lowering.effect_expr_to_rust import addr_taken_slots, field_elem_sizes

    if isinstance(expr, Var):
        slot = addr_taken_slots().get(expr.name)
        if slot is not None:
            return str(slot)
        # Emission fallback: in the flat word-addressable model a variable's
        # value IS its memory address (mirrors the Rust lowering's __read/__write
        # model). This makes Field/Index lvalues addressable without the
        # Rust-lowering tables.
        return f"(read {expr.name})"
    if isinstance(expr, Deref):
        return render_isir_expr(expr.ptr)
    if isinstance(expr, Field):
        base_addr = _addr_of(expr.base)
        if base_addr is None and isinstance(expr.base, Var):
            base_addr = render_isir_expr(expr.base)
        if base_addr is None and isinstance(expr.base, Call):
            # A pointer-returning call (e.g. OsCurrUserGet) IS an address in the
            # word model: the field reads at (call + offset).
            base_addr = render_isir_expr(expr.base)
        offset = _field_offset_of(expr.base, expr.name)
        if base_addr is None or offset is None:
            return None
        return f"(add {base_addr} {offset})"
    if isinstance(expr, Index):
        base_addr = _addr_of(expr.base)
        if base_addr is None and isinstance(expr.base, Var):
            base_addr = render_isir_expr(expr.base)
        elem = field_elem_sizes().get(expr.base.name, 1) if isinstance(expr.base, Field) else 1
        idx = render_isir_expr(expr.index)
        if base_addr is None:
            return None
        if elem != 1:
            idx = f"(mul {idx} {elem})"
        return f"(add {base_addr} {idx})"
    if isinstance(expr, AddrOf):
        return _addr_of(expr.target)
    return None


def unsupported_constructs(effect: EffectExpr) -> list[str]:
    """Constructs the InterScope DSL cannot represent (its lowerings silently
    skip unknown operators, so these must be surfaced before invoking it)."""
    found: list[str] = []

    def note(kind: str, detail: str) -> None:
        found.append(f"{kind}: {detail}")

    def walk_expr(e: Expr) -> None:
        if isinstance(e, Var) and e.name not in _STATE_NAMES and e.name not in _INPUT_NAMES:
            note("unknown-register", f"read of '{e.name}' (not a module register/input)")
        if isinstance(e, AddrOf) and _addr_of(e.target) is None:
            note("field-offset-unknown", f"no word address for &{type(e.target).__name__}")
        if isinstance(e, Call) and e.name not in _SUPPORTED_OPS:
            note("unknown-operator", f"call '{e.name}' (no uninterpreted functions in the InterScope DSL)")
        for value in vars(e).values():
            if isinstance(value, Expr):
                walk_expr(value)
            elif isinstance(value, tuple):
                for item in value:
                    if isinstance(item, Expr):
                        walk_expr(item)

    def walk(e: EffectExpr) -> None:
        if isinstance(e, (SetUpdate, Quantified, Choice)):
            note("unsupported-construct", type(e).__name__)
        if isinstance(e, (LabeledBlock, BreakLabel)):
            note("unsupported-construct", type(e).__name__)
        if isinstance(e, Assign):
            walk_expr(e.expr)
            if isinstance(e.target, Var):
                if e.target.name in _INPUT_NAMES:
                    note("write-to-input", f"'{e.target.name}' (C params are mutable; ISIR inputs are not)")
                elif e.target.name not in _STATE_NAMES:
                    note("write-to-unknown", f"'{e.target.name}'")
            elif isinstance(e.target, (Field, Index, Deref)):
                if _addr_of(e.target) is None:
                    note("field-offset-unknown", f"no word offset for {type(e.target).__name__} target")
                walk_expr(e.target.base)
                if isinstance(e.target, Index):
                    walk_expr(e.target.index)
            elif isinstance(e.target, AddrOf):
                if _addr_of(e.target) is None:
                    note("field-offset-unknown", "address-of target has no word address")
        if isinstance(e, CallEffect):
            if e.name not in _SUPPORTED_OPS:
                note("unknown-operator", f"call '{e.name}' (no uninterpreted functions in the InterScope DSL)")
            for a in e.args:
                walk_expr(a)
        if isinstance(e, ExprStmt):
            walk_expr(e.expr)
        if isinstance(e, Return):
            if e.expr is not None:
                walk_expr(e.expr)
        for value in vars(e).values():
            if isinstance(value, EffectExpr):
                walk(value)
            elif isinstance(value, tuple):
                for item in value:
                    if isinstance(item, EffectExpr):
                        walk(item)

    walk(effect)
    # de-duplicate while preserving order
    return list(dict.fromkeys(found))


def render_isir_lvalue(expr: Expr) -> str:
    """Render an assignment target as an ISIR write location."""
    if isinstance(expr, Var):
        return expr.name
    return render_isir_expr(expr)  # Field/Index → (field …)/(select …)


def flattened_constructs(effect: EffectExpr) -> list[str]:
    """Names of control-flow constructs that ``effect_to_actions`` flattens.

    The single-rule action list drops all guards: both branches of a conditional
    and exactly one pass of any loop body are emitted unconditionally. Callers
    should surface this so proof results on the emitted module are treated as
    conditional on the C semantics.
    """
    found: list[str] = []

    def walk(e: EffectExpr) -> None:
        if isinstance(e, Conditional):
            found.append("Conditional")
            walk(e.then)
            walk(e.else_)
        elif isinstance(e, (While, ForRange, Iterator, DoWhile)):
            found.append(type(e).__name__)
            walk(e.body)
        elif isinstance(e, ForC):
            found.append("ForC")
            walk(e.init)
            walk(e.step)
            walk(e.body)
        elif isinstance(e, Sequence):
            for item in e.items:
                walk(item)
        elif isinstance(e, Let):
            walk(e.value)
            walk(e.body)
        elif isinstance(e, Quantified):
            found.append("Quantified")
            walk(e.body)
        elif isinstance(e, Choice):
            found.append("Choice")
            walk(e.body)

    walk(effect)
    return found


def effect_to_actions(effect: EffectExpr) -> list[str]:
    """Flatten an ``EffectExpr`` into ISIR rule actions (``write``/``mem_write`` S-expressions)."""
    actions: list[str] = []

    def walk(e: EffectExpr) -> None:
        if isinstance(e, Assign):
            value = render_isir_expr(e.expr)
            no_context = not _STATE_NAMES and not _INPUT_NAMES
            if isinstance(e.target, Var):
                if e.target.name in _STATE_NAMES or no_context:
                    actions.append(f"(write {e.target.name} {value})")
                # Writes to inputs/unknowns are not representable (the DSL write
                # action requires a register); unsupported_constructs() flags them.
            elif isinstance(e.target, (Field, Index, Deref)):
                addr = _addr_of(e.target)
                if addr is not None:
                    actions.append(f"(mem_write {MEM_NAME} {addr} {value})")
                else:
                    actions.append(f"(write {render_isir_lvalue(e.target)} {value})")
            else:
                actions.append(f"(write {render_isir_lvalue(e.target)} {value})")
        elif isinstance(e, Sequence):
            for item in e.items:
                walk(item)
        elif isinstance(e, ExprStmt):
            # Bare Var/literal statements have no side effect (they appear for
            # desugaring markers) — emitting them as actions would put garbage
            # in the rule (e.g. the input name itself as an action).
            if isinstance(e.expr, (Var, IntLit, BoolLit)):
                pass
            else:
                actions.append(render_isir_expr(e.expr))
        elif isinstance(e, Conditional):
            walk(e.then)
            walk(e.else_)
        elif isinstance(e, (While, ForRange, Iterator, DoWhile)):
            walk(e.body)
        elif isinstance(e, ForC):
            walk(e.init)
            walk(e.step)
            walk(e.body)
        elif isinstance(e, Let):
            walk(e.value)
            walk(e.body)
        elif isinstance(e, (Quantified, Choice)):
            walk(e.body)
        elif isinstance(e, (Skip, Return)):
            pass
        else:
            actions.append(str(e))

    walk(effect)
    return actions


def build_clocks_resets() -> tuple[list[dict], list[dict]]:
    clocks = [{"name": "clk", "edge": "posedge"}]
    resets = [{"name": "rst", "polarity": "active_high", "async": False, "affects": "all"}]
    return clocks, resets


def build_state(state_vars: list[tuple[str, str]]) -> list[dict]:
    registers = [{"name": name, "kind": "register", "type": isir_type(typ), "initial": 0} for name, typ in state_vars]
    # Flat word-addressable memory (mirrors the lowering's `static mut MEM`),
    # so Field/Deref/Index accesses render as (mem_read/mem_write mem …).
    registers.append(
        {"name": MEM_NAME, "kind": "memory", "type": {"type": "memory", "elem": "bits<32>", "depth": MEM_DEPTH}}
    )
    return registers


def build_inputs(params: list[tuple[str, str]]) -> list[dict]:
    return [{"name": name, "direction": "input", "type": isir_type(typ)} for name, typ in params]


def build_rules(function: str, effect: EffectExpr) -> list[dict]:
    rules = [{"name": function, "action": effect_to_actions(effect)}]
    notes: list[str] = []
    flattened = flattened_constructs(effect)
    if flattened:
        kinds = ", ".join(sorted(set(flattened)))
        notes.append(f"control-flow-flattened: {kinds} — guards dropped by single-rule emission")
    unsupported = unsupported_constructs(effect)
    if unsupported:
        notes.append("unsupported-op: " + "; ".join(unsupported))
    if notes:
        rules[0]["notes"] = " | ".join(notes)
    return rules


def build_directives(contract: ContractLayer) -> list[dict]:
    return [
        {"type": "assume", "name": f"pre_{i}", "expression": p.expression} for i, p in enumerate(contract.preconditions)
    ]


def build_properties(contract: ContractLayer) -> list[dict]:
    return [
        {"name": f"post_{i}", "kind": "safety", "expression": {"kind": "always", "operand": p.expression}}
        for i, p in enumerate(contract.postconditions)
    ]


def build_proof_obligations(contract: ContractLayer, backend: str = "acl2") -> list[dict]:
    """Emit proof obligations for the postconditions.

    ``backend`` is the InterScope prover target (``koika``/``acl2``/``model_checking``).
    ``model_checking`` is an *engine* (not a ``backend`` — the schema's ``backend``
    enum is only ``koika|kōika|acl2``), so it is emitted as ``engine: model_checking``
    with no ``backend`` field. ``acl2`` is the default (binary + acl2-mcp + mcp all
    available locally); ``koika`` needs the OCaml/Coq toolchain, ``model_checking``
    needs SymbiYosys.
    """
    if backend == "model_checking":
        return [
            {"property": f"post_{i}", "status": "unproved", "engine": "model_checking"}
            for i in range(len(contract.postconditions))
        ]
    return [
        {"property": f"post_{i}", "status": "unproved", "engine": "theorem_proving", "backend": backend}
        for i in range(len(contract.postconditions))
    ]


def collect_uninterpreted_calls(effect: EffectExpr) -> dict[str, dict[str, Any]]:
    """Collect the call heads the effect uses that the ISIR DSL does not define.

    Returns ``{name: {"arity": int, "effect": "pure"|"stateful"}}`` — the
    declaration set for the module's ``functions`` section. Expression-position
    calls are pure; action-position calls (``CallEffect``) are stateful and
    follow the functional state-passing convention. Arity-0 entries (unknown
    variable reads) register the module's uninterpreted constants so rendering
    emits them bare.
    """
    global _CONSTANT_NAMES
    from litespec.lir import Call, CallEffect, Expr

    found: dict[str, dict[str, Any]] = {}

    def visit_call(name: str, argc: int, stateful: bool) -> None:
        if name in _SUPPORTED_OPS or _is_cast_identity(name):
            return
        entry = found.setdefault(name, {"arity": argc, "effect": "stateful" if stateful else "pure"})
        entry["arity"] = max(entry["arity"], argc)
        if stateful:
            entry["effect"] = "stateful"

    def walk_expr(e: Expr) -> None:
        if isinstance(e, Var) and e.name not in _STATE_NAMES and e.name not in _INPUT_NAMES:
            visit_call(e.name, 0, False)  # uninterpreted constant
        if isinstance(e, Call):
            visit_call(e.name, len(e.args), False)
        for value in vars(e).values():
            if isinstance(value, Expr):
                walk_expr(value)
            elif isinstance(value, tuple):
                for item in value:
                    if isinstance(item, Expr):
                        walk_expr(item)

    def walk(e: EffectExpr) -> None:
        if isinstance(e, CallEffect):
            visit_call(e.name, len(e.args), True)
        if isinstance(e, Assign):
            walk_expr(e.expr)
            if isinstance(e.target, (Field, Index)):
                walk_expr(e.target.base)
        if isinstance(e, ExprStmt):
            # A bare Call statement renders as a bare action application in
            # effect_to_actions — action position, hence stateful (R10); its
            # nested argument calls must be declared too.
            if isinstance(e.expr, Call):
                visit_call(e.expr.name, len(e.expr.args), True)
                for arg in e.expr.args:
                    walk_expr(arg)
            else:
                walk_expr(e.expr)
        if isinstance(e, Return) and e.expr is not None:
            walk_expr(e.expr)
        # Conditions of control flow carry calls too (e.g. scheduler queries).
        cond = getattr(e, "cond", None)
        if isinstance(cond, Expr):
            walk_expr(cond)
        for value in vars(e).values():
            if isinstance(value, EffectExpr):
                walk(value)
            elif isinstance(value, tuple):
                for item in value:
                    if isinstance(item, EffectExpr):
                        walk(item)

    walk(effect)
    _CONSTANT_NAMES = frozenset(name for name, info in found.items() if info["arity"] == 0)
    return found


def build_functions(effect: EffectExpr) -> list[dict[str, Any]]:
    """The ``functions`` module section: R1-shaped UF declarations."""
    declared = []
    for name, info in sorted(collect_uninterpreted_calls(effect).items()):
        arity = info["arity"]
        declared.append(
            {
                "name": name,
                "arity": arity,
                "inputs": [{"name": f"a{i}", "type": "bits<32>"} for i in range(arity)],
                "output": {"type": "bits<32>"},
                "effect": info["effect"],
                "contract": {"preconditions": [], "postconditions": [], "frame": {}, "axioms": []},
            }
        )
    return declared


def emit_isir_module(
    name: str,
    state_vars: list[tuple[str, str]],
    effect: EffectExpr,
    contract: ContractLayer | None = None,
    params: list[tuple[str, str]] | None = None,
    backend: str = "acl2",
) -> dict[str, Any]:
    """Build an ISIR module dict from LIR state vars, an effect, and a contract.

    ``backend`` selects the InterScope prover target for the emitted proof
    obligations (``koika``/``acl2``/``model_checking``).
    """
    contract = contract or ContractLayer()
    clocks, resets = build_clocks_resets()
    # Register the name space so expressions render registers as (read x) and
    # inputs as bare names, and so writes to inputs are flagged.
    set_emission_context([n for n, _ in state_vars], [n for n, _ in (params or [])])
    _emitted_functions = collect_uninterpreted_calls(effect)
    module: dict[str, Any] = {
        "name": name,
        "clocks": clocks,
        "resets": resets,
        "state": build_state(state_vars),
        "rules": build_rules(name, effect),
    }
    if params:
        module["inputs"] = build_inputs(params)
    functions = [
        {
            "name": name,
            "arity": info["arity"],
            "inputs": [{"name": f"a{i}", "type": "bits<32>"} for i in range(info["arity"])],
            "output": "bits<32>",
            "effect": info["effect"],
            "contract": {"pre": [], "post": [], "frame": [], "axioms": []},
        }
        for name, info in sorted(_emitted_functions.items())
    ]
    if functions:
        module["functions"] = functions
    # Emit the LIR→ISIR abstraction relation α: the α map
    # expression + its signal scope, so the lir_to_isir seam can check coherence.
    from litespec.abstraction import derive_abstraction_relation, synthesize_signal_scope

    signals = synthesize_signal_scope(state_vars)
    relation = derive_abstraction_relation(state_vars, signals)
    module["abstraction"] = {"relation": relation.model_dump(), "signals": signals}

    # Emit the ConcAbsDialect (rely-guarantee) when the effect carries concurrency
    # constructs (atomics / spin-lock / per-CPU).
    from litespec.interscope.dialects import derive_conc_abs_dialect

    conc = derive_conc_abs_dialect(effect)
    if conc.atomic_actions or conc.context != "atomic" or conc.threads != ["cpu_0"]:
        module["conc_abstraction"] = conc.model_dump()

    directives = build_directives(contract)
    properties = build_properties(contract)
    obligations = build_proof_obligations(contract, backend=backend)
    if directives:
        module["directives"] = directives
    if properties:
        module["properties"] = properties
    if obligations:
        module["proof_obligations"] = obligations
    return {"isir_version": "0.1", "module": module}


def dumps_isir(isir: dict[str, Any]) -> str:
    """Serialize an ISIR module to ``.isir`` YAML text."""
    return yaml.safe_dump(isir, sort_keys=False, allow_unicode=True)
