# tests/unit/test_lir_json.py
#
# Tests for the deterministic LIR JSON codec and the generation-time dump.

import hashlib
import json

from litespec.extraction.c_to_lir import extract_function
from litespec.extraction.config import Config
from litespec.lir.effect_expr_ast import (
    AddrOf,
    Assign,
    BinOp,
    BreakLabel,
    Call,
    CallEffect,
    Conditional,
    Deref,
    DoWhile,
    ExprStmt,
    Field,
    ForC,
    Guard,
    IntLit,
    Iterator,
    LabeledBlock,
    Let,
    Quantified,
    Return,
    Sequence,
    SetUpdate,
    Skip,
    Var,
    While,
)
from litespec.lir.lir_dump import dump_lir, update_lir_manifest, write_lir_dump
from litespec.lir.lir_json import (
    dumps_effect,
    effect_from_json,
    effect_to_json,
    loads_effect,
)
from litespec.lir.parser import parse_effect
from litespec.type_mapping import load_type_model


def _rich_effect():
    from litespec.lir.effect_expr_ast import Compare

    return Sequence(
        (
            Assign(Var("x"), IntLit(1)),
            Conditional(
                Compare("=", Var("q"), IntLit(0)),
                Assign(Field(Var("q"), "size"), Deref(Var("p"))),
                ExprStmt(Call("OsHookCall", (Var("pool"), AddrOf(Var("x"))))),
            ),
            While(
                BinOp("<", Var("i"), Var("n")),
                Sequence((Assign(Var("i"), BinOp("+", Var("i"), IntLit(1))),)),
            ),
            DoWhile(Skip(), Var("cond")),
            ForC(
                "k",
                "Nat",
                Assign(Var("k"), IntLit(0)),
                BinOp("<", Var("k"), Var("n")),
                Assign(Var("k"), BinOp("+", Var("k"), IntLit(1))),
                Skip(),
            ),
            Let("t", "Nat", Assign(Var("t"), IntLit(0)), ExprStmt(Var("q"))),
            Quantified("forall", "z", "Nat", "S", Skip()),
            LabeledBlock("L", Sequence((BreakLabel("L"),))),
            Iterator("it", "Nat", Var("list"), Skip()),
            CallEffect("LOS_SpinLockSave", (Var("intSave"),)),
            Guard(BinOp(">", Var("n"), IntLit(0))),
            SetUpdate("x", "y", IntLit(1), IntLit(2)),
            Return(IntLit(0)),
        )
    )


def test_codec_round_trips_rich_effect():
    effect = _rich_effect()
    data = effect_to_json(effect)
    assert data["node"] == "Sequence"
    assert effect_from_json(data) == effect
    assert loads_effect(dumps_effect(effect)) == effect


def test_codec_round_trips_parsed_effect():
    effect = parse_effect("seq { x' = 1; if x < 0 then y' = 2 else y' = 3 }")
    assert effect_from_json(effect_to_json(effect)) == effect


def test_codec_deterministic_bytes():
    effect = _rich_effect()
    assert dumps_effect(effect) == dumps_effect(effect)
    assert dumps_effect(effect) == dumps_effect(effect_from_json(effect_to_json(effect)))


def test_codec_rejects_unknown_node():
    import pytest

    with pytest.raises(ValueError, match="unknown"):
        effect_from_json({"node": "Nope"})
    # craft an unknown node at effect level
    from litespec.lir.lir_json import _effect_from_json

    with pytest.raises(ValueError, match="unknown effect node"):
        _effect_from_json({"node": "Mystery"})
    with pytest.raises(ValueError, match="unknown expression node"):
        from litespec.lir.lir_json import _expr_from_json

        _expr_from_json({"node": "MysteryExpr"})


def test_dump_document_is_deterministic_and_timestampless():
    src = b"unsigned int f(unsigned int n) { return n + 1; }"
    fn = extract_function(src, "f", type_model=load_type_model("liteos"), config=Config())
    d1 = dump_lir(fn, word_bits=32, type_model="liteos", source_file="x.c", source_commit="abc", target="liteos")
    d2 = dump_lir(fn, word_bits=32, type_model="liteos", source_file="x.c", source_commit="abc", target="liteos")
    text1 = json.dumps(d1, indent=2, sort_keys=True)
    text2 = json.dumps(d2, indent=2, sort_keys=True)
    assert text1 == text2
    assert "timestamp" not in text1.lower()
    assert d1["format"] == "litespec-lir/1"
    assert d1["function"] == "f"
    assert d1["effect"]["node"] == "Return"


def test_write_dump_and_manifest(tmp_path):
    src = b"unsigned int f(unsigned int n) { return n + 1; }"
    fn = extract_function(src, "f", type_model=load_type_model("liteos"), config=Config())
    for name in ("f", "g"):
        write_lir_dump(tmp_path / f"{name}.lir", fn, word_bits=32, type_model="liteos")
    manifest = update_lir_manifest(tmp_path)
    data = json.loads(manifest.read_text())
    assert data["format"] == "litespec-lir-manifest/1"
    assert sorted(data["files"]) == ["f.lir", "g.lir"]
    for rel, digest in data["files"].items():
        assert digest == hashlib.sha256((tmp_path / rel).read_bytes()).hexdigest()
    # re-generation is byte-identical
    before = manifest.read_bytes()
    update_lir_manifest(tmp_path)
    assert manifest.read_bytes() == before


def test_real_extraction_dump_round_trip():
    from pathlib import Path

    src = (
        Path("/tmp/los_memory_a.c").read_bytes()
        if Path("/tmp/los_memory_a.c").exists()
        else b"unsigned int f(unsigned int n){return n+1;}"
    )
    name = "LOS_MemAlloc" if Path("/tmp/los_memory_a.c").exists() else "f"
    fn = extract_function(src, name, type_model=load_type_model("liteos"), config=Config())
    assert effect_from_json(effect_to_json(fn.effect)) == fn.effect
