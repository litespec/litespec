# tests/unit/test_fix_regressions.py
#
# Regression tests for the 2026-11 fixes (ternary/designated-init/DoWhile/safe-wrapper/ISIR notes).

from pathlib import Path

import pytest

from litespec.extraction import extract_function
from litespec.extraction.config import Config
from litespec.extraction.translation_validator import validate_translation
from litespec.hoare import derive_hoare_decomposition
from litespec.interscope.isir import emit_isir_module
from litespec.lir.effect_expr_ast import Assign, DoWhile, IntLit, Var, render_expr
from litespec.lowering.safe_api_emitter import emit_safe_api
from litespec.type_mapping import load_type_model


def test_ternary_statement_preserves_branch_side_effects():
    src = b"unsigned int f(unsigned int *q) { unsigned int n = 0; ((*q + 1) == 3) ? (*q = 0) : ((*q)++); return n; }"
    fn = extract_function(src, "f")
    txt = render_expr(fn.effect)
    # the ternary becomes a real Conditional with Assign branches, not an ExprStmt
    # that drops the writes
    assert "Conditional(" in txt and "Assign(" in txt


def test_designated_initializer_struct():
    src = b"""
typedef unsigned int UINT32;
struct M { UINT32 a; UINT32 b; };
UINT32 f(UINT32 x) { struct M m = { .a = x, .b = x + 1 }; return m.a + m.b; }
"""
    fn = extract_function(src, "f")
    txt = render_expr(fn.effect)
    assert ".a =" not in txt  # no raw designator text leaked
    assert "name='a'" in txt and "name='b'" in txt  # field assignments present


def test_designated_initializer_array_of_struct():
    src = b"""
typedef unsigned int UINT32;
struct M { UINT32 a; UINT32 b; };
UINT32 f(UINT32 x) { struct M ms[] = { { .a = x }, { .a = x + 1 } }; return ms[0].a + ms[1].a; }
"""
    fn = extract_function(src, "f")
    txt = render_expr(fn.effect)
    assert ".a =" not in txt
    assert "Index(" in txt and "name='a'" in txt


def test_dowhile_decomposes_with_children():
    effect = DoWhile(Assign(Var("x"), IntLit(0)), Var("c"))
    result = derive_hoare_decomposition(effect, "f")
    while_parts = [sp for sp in result.sub_parts if "while" in sp.name or sp.hoare_triple.rule.rule == "while"]
    assert any(sp.kind == "while_header" for sp in while_parts)
    assert any(sp.kind == "while_body" for sp in while_parts)
    assert any(sp.kind == "while_exit" for sp in while_parts)


def test_translation_validator_ignores_callees():
    src = b"unsigned int helper(unsigned int x) { return x + 1; }\nunsigned int f(unsigned int n) { return helper(n); }"
    fn = extract_function(src, "f")
    errors = validate_translation(fn)
    assert errors == [] or "helper" not in " ".join(errors)


def test_safe_wrapper_calls_emitted_name():
    safe = emit_safe_api("f", [("n", "Nat")], "Nat")
    assert "f(n)" in safe and "f_unsafe" not in safe and "unsigned" not in safe


def test_safe_unsafe_pair_compiles():
    import shutil
    import subprocess
    import tempfile

    if shutil.which("rustc") is None:
        pytest.skip("rustc not available")
    from litespec.lowering.port_module import port_module
    from litespec.lowering.rust_type_mapping import set_type_model

    src = b"unsigned int f(unsigned int n) { return n + 1; }"
    set_type_model(load_type_model("liteos"))
    rust = port_module(src, ["f"], load_type_model("liteos"), config=Config(), executable=False)
    safe = emit_safe_api("f", [("n", "Nat")], "Nat")
    with tempfile.TemporaryDirectory() as d:
        p = Path(d) / "m.rs"
        p.write_text(rust + "\n" + safe)
        r = subprocess.run(
            ["rustc", "--edition", "2021", "--crate-type", "lib", str(p), "-o", str(Path(d) / "libm.rlib")],
            capture_output=True,
            text=True,
        )
        assert r.returncode == 0, r.stderr[:300]


def test_isir_flattening_notes():
    src = b"unsigned int f(unsigned int x) { if (x > 0) { return 1; } return 0; }"
    fn = extract_function(src, "f")
    isir = emit_isir_module("f", fn.state_vars, fn.effect, params=fn.parameters)
    note = isir["module"]["rules"][0].get("notes", "")
    assert "control-flow-flattened" in note
    assert "Conditional" in note


def test_seam_reports_flattening_and_void_warnings():
    from litespec.equivalence.dispatch import dispatch

    src = b"void f(unsigned int *p) { if (*p != 0) { *p = 0; } }"
    fn = extract_function(src, "f")
    isir = emit_isir_module("f", fn.state_vars, fn.effect, params=fn.parameters)
    r = dispatch("lir_to_isir", lir=fn, isir=isir)
    assert any("flattened" in w for w in r.warnings)


def test_isir_field_renders_mem_read_with_offset():
    from litespec.interscope.isir import render_isir_expr, set_emission_context
    from litespec.lir.effect_expr_ast import Field, Var
    from litespec.lowering.effect_expr_to_rust import (
        set_field_offsets,
        set_scoped_field_offsets,
        set_var_struct_types,
    )

    set_emission_context(["b"], [])
    set_var_struct_types({"b": "Block"})
    set_scoped_field_offsets({"Block.size": 2})
    set_field_offsets({})
    assert render_isir_expr(Field(Var("b"), "size")) == "(mem_read mem (add (read b) 2))"


def test_isir_deref_renders_mem_read():
    from litespec.interscope.isir import render_isir_expr, set_emission_context
    from litespec.lir.effect_expr_ast import Deref, Var

    set_emission_context(["p"], [])
    assert render_isir_expr(Deref(Var("p"))) == "(mem_read mem (read p))"


def test_isir_input_renders_bare_name():
    from litespec.interscope.isir import render_isir_expr, set_emission_context
    from litespec.lir.effect_expr_ast import Var

    set_emission_context([], ["pool"])
    assert render_isir_expr(Var("pool")) == "pool"


def test_unsupported_constructs_flag_calls_and_input_writes():
    from litespec.interscope.isir import set_emission_context, unsupported_constructs
    from litespec.lir.effect_expr_ast import Assign, Call, IntLit, Sequence, Var

    set_emission_context(["acc"], ["pool"])
    effect = Sequence(
        (
            Assign(Var("pool"), IntLit(0)),  # writing an input
            Assign(Var("acc"), Call("OsMemAlloc", (Var("pool"),))),  # unknown call
        )
    )
    problems = unsupported_constructs(effect)
    assert any("write-to-input" in p and "pool" in p for p in problems)
    assert any("unknown-operator" in p and "OsMemAlloc" in p for p in problems)


def test_structural_backend_ignores_mem_memory():
    from litespec.interscope.backends import discharge
    from litespec.interscope.isir import emit_isir_module
    from litespec.lir.parser import parse_effect

    isir = emit_isir_module("f", [("acc", "Nat")], parse_effect("acc' = 0"))
    res = discharge(isir)
    assert res.status == "pass"
    assert any("1 rule(s) refine 1 state variable(s)" in r for r in res.reports)


def test_choice_node_parses_and_binds():
    from litespec.lir.effect_expr_ast import Choice
    from litespec.lir.parser import parse_effect

    e = parse_effect("choose n : Nat in 0..fifo_depth, rx_count' = rx_count + n")
    assert isinstance(e, Choice)
    assert e.domain == "0..fifo_depth"
    assert "n" not in e.fv()  # binder excluded
    assert "fifo_depth" in e.fv()
    assert e.bound() == {"n"}


def test_choice_substitution_is_capture_avoiding():
    from litespec.lir.effect_expr_ast import Var
    from litespec.lir.parser import parse_effect

    e = parse_effect("choose n : Nat in 0..lim, rx_count' = rx_count + n")
    # substituting a body variable with the binder's name captures it: rename
    renamed = e.substitute("rx_count", Var("n"))
    assert renamed.name != "n"  # fresh binder
    assert "n" in renamed.fv()  # the substituted value is free after the rename


def test_choice_codec_round_trip():
    from litespec.lir.lir_json import effect_from_json, effect_to_json
    from litespec.lir.parser import parse_effect

    e = parse_effect("choose n : Nat in 0..fifo_depth, rx_count' = rx_count + n")
    assert effect_from_json(effect_to_json(e)) == e


def test_choice_lowering_fails_loudly():
    from litespec.lir.parser import parse_effect
    from litespec.lowering.effect_expr_to_rust import RustEmitter, reset_addr_slots, set_addr_taken, set_field_offsets

    set_field_offsets({})
    reset_addr_slots()
    set_addr_taken({})
    e = parse_effect("choose n : Nat in 0..lim, rx_count' = n")
    rendered = "\n".join(RustEmitter({}).render(e))
    assert 'compile_error!("Choice lowering not supported' in rendered


def test_choice_hoare_rule_and_decomposition():
    from litespec.hoare.hoare_decomposition import derive_hoare_decomposition
    from litespec.hoare.rule_reference import rule_of_command
    from litespec.lir.parser import parse_effect

    e = parse_effect("choose n : Nat in 0..lim, rx_count' = n")
    assert rule_of_command(e) == "choice"
    result = derive_hoare_decomposition(e, "f")
    assert any(sp.kind == "other" and "quant_body" in sp.name for sp in result.sub_parts)


def test_ec_impure_conformance_catches_wrong_field_walk():
    """Upgrade 1: a mutated field walk now fails the C↔LIR seam."""
    import copy
    from pathlib import Path as _P

    REPO = _P(__file__).resolve().parents[2]

    from litespec.equivalence.proof_system import check_seam
    from litespec.extraction import extract_function
    from litespec.lir.effect_expr_ast import (
        Assign,
        Compare,
        Conditional,
        Field,
        IntLit,
        Return,
        Sequence,
        Skip,
        Var,
        While,
    )

    src = (REPO / "examples" / "kernel_mm" / "los_memory.c").read_bytes()
    fn = extract_function(src, "LOS_MemAlloc")
    bad = copy.deepcopy(fn)
    bad.effect = Sequence(
        items=(
            Assign(target=Var(name="result"), expr=IntLit(value=0)),
            Assign(target=Var(name="cursor"), expr=Var(name="pool")),
            While(
                cond=Compare(op="<", left=Field(base=Var(name="cursor"), name="size"), right=Var(name="size")),
                body=Sequence(
                    items=(Assign(target=Var(name="cursor"), expr=Field(base=Var(name="cursor"), name="size")),)
                ),
            ),
            Conditional(
                cond=Compare(op=">=", left=Field(base=Var(name="cursor"), name="size"), right=Var(name="size")),
                then=Sequence(items=(Assign(target=Var(name="result"), expr=Var(name="cursor")),)),
                else_=Skip(),
            ),
            Return(expr=Var(name="result")),
        )
    )
    result = check_seam("c_to_lir", "⊑", (src, bad))
    assert result.status == "fail", result.reports
    assert any("field names mismatch" in e and "next" in e for e in result.errors)
    # the correct extraction passes with joint-check evidence
    ok = check_seam("c_to_lir", "⊑", (src, fn))
    assert ok.status == "pass"
    assert any("conformance facet(s) checked against C" in r for r in ok.reports)


def test_ec_unsafe_to_safe_differential_catches_wrong_wrapper():
    """Upgrade 2: an Ok(0)-style wrapper now fails the seam (pure core)."""
    from litespec.equivalence.proof_system import check_seam
    from litespec.extraction import extract_function
    from litespec.lowering import emit_safe_api, port_module

    src = b"typedef unsigned int UINT32;\nUINT32 add(UINT32 a, UINT32 b) { return a + b; }"
    fn = extract_function(src, "add")
    rust = port_module(src, ["add"])
    good = emit_safe_api("add", [("a", "Nat"), ("b", "Nat")], "Nat")
    bad = "pub fn add_safe(a: u64, b: u64) -> Result<u64, ()> {\n    Ok(0)\n}\n"
    assert check_seam("unsafe_to_safe", "⊑", (rust, bad, (fn, "add"))).status == "fail"
    ok = check_seam("unsafe_to_safe", "⊑", (rust, good, (fn, "add")))
    assert ok.status == "pass"
    assert any("differentially verified" in r for r in ok.reports)


def test_ec_isir_rule_semantics_catch_tampered_rule():
    """Upgrade 3: a tampered rule action now fails the LIR↔ISIR seam."""
    import copy
    from pathlib import Path as _P

    REPO = _P(__file__).resolve().parents[2]

    from litespec.equivalence.proof_system import check_seam
    from litespec.extraction import attach_contract, extract_function
    from litespec.extraction.contract_attachment import synthesize_contract
    from litespec.interscope.isir import emit_isir_module

    src = (REPO / "examples" / "kernel_mm" / "los_memory.c").read_bytes()
    fn = extract_function(src, "LOS_MemAlloc")
    contract = attach_contract(src, "LOS_MemAlloc")
    if not contract.postconditions and not contract.preconditions:
        contract = synthesize_contract(fn.return_type, "LOS_MemAlloc")
    isir = emit_isir_module("LOS_MemAlloc", fn.state_vars, fn.effect, contract, params=fn.parameters)
    ok = check_seam("lir_to_isir", "⊑_α", (fn, isir))
    assert ok.status == "pass"
    assert any("rule semantics match" in r for r in ok.reports)

    tampered = copy.deepcopy(isir)
    for rule in tampered["module"]["rules"]:
        for i, a in enumerate(rule["action"]):
            if isinstance(a, str) and a.startswith("(write"):
                parts = a.split(" ")
                parts[2] = "7)"
                rule["action"][i] = " ".join(parts)
                break
    result = check_seam("lir_to_isir", "⊑_α", (fn, tampered))
    assert result.status == "fail"
    assert any("rule-semantic mismatch" in e for e in result.errors)
