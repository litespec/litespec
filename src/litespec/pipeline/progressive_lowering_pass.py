# src/litespec/pipeline/progressive_lowering_pass.py
#
# ProgressiveLoweringPass: lower non-``ForC`` loops.

from __future__ import annotations

from litespec.derivation.progressive_lowering import progressive_lower
from litespec.lir.effect_expr_ast import EffectExpr
from litespec.pipeline.pipeline_state import PipelineState


def ProgressiveLoweringPass(state: PipelineState) -> PipelineState:
    """Rewrite each LIR action's effect via the loop-construct desugaring, retaining ``ForCExpr``."""
    state.lir = {sid: progressive_lower(effect) for sid, effect in state.lir.items()}
    state.stage = "loops-lowered"
    return state


def lower_effect(effect: EffectExpr) -> EffectExpr:
    """Loop-desugaring stage: lower a single effect."""
    return progressive_lower(effect)
