# src/litespec/pipeline/for_c_lowering_pass.py
#
# ForCLoweringPass: desugar every ``ForCExpr``.

from __future__ import annotations

from litespec.derivation.for_c_desugaring import desugar_for_c_in
from litespec.lir.effect_expr_ast import EffectExpr
from litespec.pipeline.pipeline_state import PipelineState


def ForCLoweringPass(state: PipelineState) -> PipelineState:
    """Rewrite each LIR action's effect via the ForC-desugaring derivation; a second pass is a no-op."""
    state.lir = {sid: desugar_for_c_in(effect) for sid, effect in state.lir.items()}
    state.stage = "forc-desugared"
    return state


def lower_effect(effect: EffectExpr) -> EffectExpr:
    """ForC-desugaring stage: lower a single effect."""
    return desugar_for_c_in(effect)
