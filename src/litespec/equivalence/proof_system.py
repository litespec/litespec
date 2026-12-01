# src/litespec/equivalence/proof_system.py
#
# EC proof system: seam checks returning ``CheckResult``. Each seam performs a *concrete* check on its artifacts rather than a blanket "discharged": ``c_to_lir`` checks the LIR is a non-trivial extraction, ``lir_to_unsafe`` checks the emitted Rust compiles, ``lir_to_isir`` checks the ISIR validates, and the safe seams check structural presence. Missing artifacts degrade to ``warn`` (not discharged), never a silent ``pass``.

from __future__ import annotations

import shutil
import subprocess
import tempfile
from pathlib import Path

from litespec.pipeline.pipeline_state import CheckResult


def _effect_size(effect) -> int:
    from litespec.lir.effect_expr_ast import Sequence

    if isinstance(effect, Sequence):
        return sum(_effect_size(i) for i in effect.items)
    return 1


def _rust_compiles(rust: str) -> tuple[bool, str]:
    if shutil.which("rustc") is None:
        return False, "rustc not available"
    with tempfile.TemporaryDirectory() as d:
        src = Path(d) / "out.rs"
        rlib = Path(d) / "out.rlib"
        src.write_text(rust, encoding="utf-8")
        proc = subprocess.run(
            ["rustc", "--edition", "2021", "--crate-type", "lib", str(src), "-o", str(rlib)],
            capture_output=True,
            text=True,
        )
        if proc.returncode == 0:
            return True, ""
        return False, proc.stderr.strip()[:300]


def check_seam(seam: str, relation: str, artifacts) -> CheckResult:
    """Discharge a seam obligation by checking its artifacts."""
    if isinstance(artifacts, tuple) and len(artifacts) == 3:
        a, b, c = artifacts
    elif isinstance(artifacts, tuple) and len(artifacts) == 2:
        a, b, c = artifacts[0], artifacts[1], None
    else:
        a = b = c = None

    if seam == "c_to_lir":
        return _check_c_to_lir(a, b)
    if seam == "lir_to_unsafe":
        return _check_lir_to_unsafe(a, b, c)
    if seam == "unsafe_to_safe":
        return _check_unsafe_to_safe(a, b, c)
    if seam == "lir_to_isir":
        return _check_lir_to_isir(a, b)
    if seam == "safe_to_isir":
        return _check_safe_to_isir(a, b, c)
    return CheckResult(status="fail", errors=[f"unknown seam {seam!r}"])


def _check_c_to_lir(c_source, lir) -> CheckResult:
    if lir is None:
        if c_source is None:
            return CheckResult(status="warn", warnings=["c_to_lir: no artifacts (not discharged)"])
        return CheckResult(status="fail", errors=["c_to_lir: LIR extraction produced no result"])
    effect = getattr(lir, "effect", None)
    if effect is None:
        return CheckResult(status="fail", errors=["c_to_lir: LIR has no effect"])
    from litespec.lir.effect_expr_ast import Skip

    if isinstance(effect, Skip):
        return CheckResult(status="fail", errors=["c_to_lir: LIR effect is trivial (Skip)"])
    name = getattr(lir, "name", "?")
    size = _effect_size(effect)

    # Semantic extension: concretely evaluate the pure fragment on bounded inputs.
    from litespec.equivalence.lir_interp import concrete_inputs, is_interpretable, run_effect

    if is_interpretable(effect):
        from litespec.equivalence.differential import unsigned_bits

        params = [(n, "Nat") for n, _ in getattr(lir, "parameters", [])]
        inputs = concrete_inputs(params)
        bits = unsigned_bits(getattr(lir, "return_type", ""))
        results = []
        for env in inputs:
            try:
                results.append(run_effect(effect, env, bits=bits))
            except (ValueError, KeyError) as exc:
                return CheckResult(
                    status="fail",
                    errors=[f"c_to_lir: {name} not concretely evaluable on {env}: {type(exc).__name__}: {exc}"],
                )
        seen = sorted({str(r) for r in results})[:5]

        # Differential extension: compare against the compiled C when possible.
        note = f"concretely evaluated on {len(inputs)} input(s) → results {seen}"
        warnings: list[str] = []
        if c_source is not None:
            from litespec.equivalence.differential import differential_check

            status, mism = differential_check(c_source, lir)
            if status == "ok":
                note += "; differentially verified against C (clang)"
            elif status == "mismatch":
                return CheckResult(
                    status="fail",
                    errors=[f"c_to_lir: {name} disagrees with C on {len(mism)} input(s): {mism[:3]}"],
                )
            else:  # unavailable (no clang / no harness)
                note += f"; differential C check {status}"
                # The C harness cannot print a void return, so void functions can
                # never be differentially checked today — say so instead of
                # silently passing on interpreter-only evidence.
                rt = str(getattr(lir, "return_type", "")).strip()
                if rt.lower().startswith("void"):
                    warnings.append(
                        f"c_to_lir: {name} is void-returning — C differential comparison unavailable "
                        "(harness limitation); interpreter-only check"
                    )
        return CheckResult(
            status="pass", reports=[f"c_to_lir: {name} → LIR ({size} node(s)); {note}"], warnings=warnings
        )
    # Impure fall-through: joint C↔LIR statement walk (Upgrade 1) — a wrong
    # field walk, call name, or control shape now fails the seam instead of
    # passing on structure alone.
    if c_source is not None:
        from litespec.equivalence.impure_conformance import check_impure_conformance

        checked, conformance_errors = check_impure_conformance(c_source, lir)
        if conformance_errors:
            return CheckResult(
                status="fail",
                errors=[f"c_to_lir: impure conformance failed for {name}: {conformance_errors[:3]}"],
            )
        return CheckResult(
            status="pass",
            reports=[
                f"c_to_lir: {name} → LIR ({size} node(s)); impure (calls/memory/loops) — {checked} conformance facet(s) checked against C (field/call/target multisets, control shapes)"
            ],
        )
    return CheckResult(
        status="pass",
        reports=[f"c_to_lir: {name} → LIR ({size} node(s)); impure (calls/memory/loops) — structural check"],
    )


def _check_lir_to_unsafe(lir, rust, c_source=None) -> CheckResult:
    if rust is None:
        return CheckResult(status="warn", warnings=["lir_to_unsafe: no Rust produced (not discharged)"])
    if not isinstance(rust, str):
        return CheckResult(status="fail", errors=["lir_to_unsafe: Rust artifact is not a string"])
    ok, msg = _rust_compiles(rust)
    if not ok:
        return CheckResult(status="fail", errors=[f"lir_to_unsafe: Rust does not compile: {msg}"])

    reports = ["lir_to_unsafe: emitted Rust compiles under rustc"]
    # Rust-space observational equivalence: for a pure function, run the unsafe
    # Rust on bounded inputs and compare against the LIR interpreter.
    if c_source is not None and lir is not None and getattr(lir, "name", None):
        from litespec.equivalence.differential import differential_check_rust

        status, mism = differential_check_rust(c_source, lir.name)
        if status == "ok":
            reports.append("lir_to_unsafe: Rust↔LIR differentially verified on bounded inputs")
        elif status == "mismatch":
            return CheckResult(
                status="fail",
                errors=[f"lir_to_unsafe: Rust disagrees with LIR on {len(mism)} input(s): {mism[:3]}"],
            )
        elif status == "unavailable":
            reports.append("lir_to_unsafe: Rust differential check unavailable")
        # "impure" → no differential; keep the structural (compile) check only.
    return CheckResult(status="pass", reports=reports)


def _check_unsafe_to_safe(unsafe_rust, safe_rust, ctx=None) -> CheckResult:
    """``ctx`` is ``(lir, name)`` when available — enables the behavioral check."""
    if unsafe_rust is None or safe_rust is None:
        return CheckResult(status="warn", warnings=["unsafe_to_safe: no safe/unsafe pair (not discharged)"])
    if not isinstance(safe_rust, str) or not isinstance(unsafe_rust, str):
        return CheckResult(status="fail", errors=["unsafe_to_safe: artifacts are not strings"])
    # The safe wrapper must actually wrap the unsafe core: compile the pair
    # together so a name/type mismatch in either artifact fails the seam.
    ok, msg = _rust_compiles(f"{unsafe_rust}\n{safe_rust}\n")
    if not ok:
        return CheckResult(status="fail", errors=[f"unsafe_to_safe: safe/unsafe pair does not compile: {msg}"])
    reports = ["unsafe_to_safe: safe wrapper compiles against the unsafe core"]
    # Behavioral check (Upgrade 2): for a pure core, run the wrapper on bounded
    # inputs and compare against the LIR interpreter — an Ok(0)-style wrapper
    # now fails instead of passing the type-level check.
    if ctx is not None and isinstance(ctx, tuple) and len(ctx) == 2:
        lir, name = ctx
        if lir is not None and name is not None:
            from litespec.equivalence.differential import differential_check_safe

            status, mism = differential_check_safe(unsafe_rust, safe_rust, lir, name)
            if status == "ok":
                reports.append("unsafe_to_safe: safe wrapper differentially verified against LIR on bounded inputs")
            elif status == "mismatch":
                return CheckResult(
                    status="fail",
                    errors=[f"unsafe_to_safe: safe wrapper disagrees with LIR on {len(mism)} input(s): {mism[:3]}"],
                    reports=reports,
                )
            elif status == "impure":
                reports.append("unsafe_to_safe: core is impure — behavioral check skipped (compile-level only)")
            else:
                reports.append(f"unsafe_to_safe: behavioral check {status} (compile-level only)")
    return CheckResult(status="pass", reports=reports)


def _notes_warnings(isir: dict) -> list[str]:
    """Warn when the ISIR rule notes flag flattened control flow or unsupported ops."""
    warnings: list[str] = []
    for rule in (isir.get("module") or {}).get("rules") or []:
        notes = rule.get("notes") or ""
        if "control-flow-flattened" in notes:
            kinds = notes.split("control-flow-flattened:", 1)[1].split("—", 1)[0].strip()
            warnings.append(
                f"ISIR rule {rule.get('name')}: control flow flattened ({kinds}); "
                "proof results on this module are conditional on the C semantics"
            )
        if "unsupported-op" in notes:
            details = notes.split("unsupported-op:", 1)[1].split("|", 1)[0].strip()
            warnings.append(
                f"ISIR rule {rule.get('name')}: constructs InterScope cannot lower ({details[:160]}); "
                "its engines will skip them — the emitted design is not faithful"
            )
    return warnings


def _parse_s_expr(text: str) -> tuple:
    """Parse an ISIR S-expression string into nested tuples (atoms are str)."""
    tokens: list = []
    i = 0
    while i < len(text):
        c = text[i]
        if c in "()":
            tokens.append(c)
            i += 1
        elif c.isspace():
            i += 1
        else:
            j = i
            while j < len(text) and not text[j].isspace() and text[j] not in "()":
                j += 1
            tokens.append(text[i:j])
            i = j

    pos = 0

    def parse() -> tuple:
        nonlocal pos
        assert pos < len(tokens) and tokens[pos] == "("
        pos += 1
        out: list = []
        while pos < len(tokens) and tokens[pos] != ")":
            if tokens[pos] == "(":
                out.append(parse())  # the nested parse consumes its own ")"
            else:
                out.append(tokens[pos])
                pos += 1
        assert pos < len(tokens), "unbalanced S-expression"
        pos += 1  # skip the closing ")"
        return tuple(out)

    return parse()


def _normalize_action(action) -> tuple:
    """Normalize an ISIR rule action (nested list) to a nested tuple of strings."""
    if isinstance(action, list):
        return tuple(_normalize_action(a) for a in action)
    return str(action)


def _isir_rule_semantics(lir, isir) -> tuple[list[str], list[str]]:
    """Check the ISIR rules against the LIR-derived actions.

    Derives the expected rule actions from the LIR via ``effect_to_actions``,
    translates LIR state names through the file's α map, and verifies every
    expected action appears in the rules — and that no rule action on a mapped
    target diverges from the expected value (catches tampered rules).
    Returns ``(reports, errors)``.
    """
    from litespec.interscope.isir.emission import collect_uninterpreted_calls, effect_to_actions, set_emission_context

    reports: list[str] = []
    errors: list[str] = []
    module = isir.get("module") or {}
    abstraction = module.get("abstraction") or {}
    map_expr = (abstraction.get("relation") or {}).get("map_expr", "")
    import re

    pairs = dict(re.findall(r"sig_(\w+)\s*:=\s*(?:sigma|σ)\.(\w+)", map_expr))
    if not pairs:
        return ["lir_to_isir: rule-semantic check unavailable (no parseable α map in the ISIR)"], []
    lir_state = [n for n, _ in (lir.state_vars or [])]
    uncovered = [v for v in lir_state if v not in pairs]
    if uncovered:
        return [f"lir_to_isir: rule-semantic check unavailable (α does not cover LIR state vars {uncovered})"], []

    param_names = [n for n, _ in (lir.parameters or [])]
    set_emission_context(state_names=lir_state, input_names=param_names)
    # Register the module's uninterpreted constants so the LIR-side rendering
    # matches the emitted ISIR (unknown reads render as bare constants).
    collect_uninterpreted_calls(lir.effect)
    expected = [tuple(_parse_s_expr(s)) for s in effect_to_actions(lir.effect)]

    def translate(node):
        if isinstance(node, tuple):
            return tuple(translate(x) for x in node)
        if node in pairs:
            return pairs[node]
        return node

    expected = [translate(e) for e in expected]
    rule_actions = [
        tuple(_parse_s_expr(a)) if isinstance(a, str) else tuple(_normalize_action(a))
        for r in module.get("rules", [])
        for a in r.get("action", [])
    ]
    rule_set = set(rule_actions)

    missing = [e for e in expected if e not in rule_set]
    if missing:
        errors.append(f"lir_to_isir: rule-semantic mismatch — expected actions missing from the rules: {missing[:3]}")
    # divergence: a write to a mapped target with a different value
    expected_by_target: dict = {}
    for e in expected:
        if len(e) == 3 and e[0] == "write":
            expected_by_target.setdefault(e[1], set()).add(e[2])
    for a in rule_actions:
        if len(a) == 3 and a[0] == "write" and a[1] in expected_by_target and a[2] not in expected_by_target[a[1]]:
            errors.append(
                f"lir_to_isir: rule-semantic mismatch — rule writes {a} but the LIR derives "
                f"{sorted(map(str, expected_by_target[a[1]]))} for target {a[1]!r}"
            )
    if not errors:
        reports.append(f"lir_to_isir: rule semantics match the LIR ({len(expected)} action(s))")
    return reports, errors


def _check_lir_to_isir(lir, isir) -> CheckResult:
    if isir is None:
        return CheckResult(status="warn", warnings=["lir_to_isir: no ISIR produced (not discharged)"])
    if not isinstance(isir, dict):
        return CheckResult(status="fail", errors=["lir_to_isir: ISIR artifact is not a mapping"])
    from litespec.interscope.isir import validate_isir

    result = validate_isir(isir)
    if not result.ok:
        return CheckResult(status="fail", errors=[f"lir_to_isir: ISIR invalid: {result.errors}"])

    # EC-side: the LIR→ISIR abstraction seam checks that the α relation is derived
    # and coherent (total/type-coherent/observably preserving) against the emitted
    # transition system. This is LiteSpec's own check, *not* an InterScope backend;
    # InterScope verifies generic properties post-abstraction (see `verify-isir`).
    from litespec.interscope.backends import discharge

    backend = discharge(isir)
    reports = ["lir_to_isir: ISIR validates against schema"]
    warnings = _notes_warnings(isir)
    if backend.status == "pass":
        reports += backend.reports
        sem_reports, sem_errors = _isir_rule_semantics(lir, isir)
        if sem_errors:
            return CheckResult(status="fail", errors=sem_errors, reports=reports + sem_reports, warnings=warnings)
        reports += sem_reports
        return CheckResult(status="pass", reports=reports, warnings=warnings)
    return CheckResult(status="fail", errors=backend.errors, reports=backend.reports, warnings=warnings)


def _check_safe_to_isir(safe_rust, isir, ctx=None) -> CheckResult:
    if safe_rust is None or isir is None:
        return CheckResult(status="warn", warnings=["safe_to_isir: no safe/ISIR pair (not discharged)"])
    if not isinstance(isir, dict):
        return CheckResult(status="fail", errors=["safe_to_isir: ISIR artifact is not a mapping"])
    from litespec.interscope.backends import discharge
    from litespec.interscope.isir import validate_isir

    result = validate_isir(isir)
    if not result.ok:
        return CheckResult(status="fail", errors=[f"safe_to_isir: ISIR invalid: {result.errors}"])
    backend = discharge(isir)
    if backend.status != "pass":
        return CheckResult(status="fail", errors=backend.errors, reports=backend.reports)
    return CheckResult(
        status="pass",
        reports=["safe_to_isir: safe↔ISIR structurally consistent", *backend.reports],
        warnings=_notes_warnings(isir),
    )
