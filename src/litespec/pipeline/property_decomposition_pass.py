# src/litespec/pipeline/property_decomposition_pass.py
#
# Implementation module for property_decomposition_pass.

from __future__ import annotations

from typing import Callable, Optional

from litespec.lir.effect_expr_ast import EffectExpr
from litespec.pathdag import build_path_dag, derive_path_dag_op
from litespec.schema.path_condition_dag import PathDagOp


def PropertyDecompositionPass(
    effect: EffectExpr,
    dag_id: str,
    *,
    fallthrough: Optional[Callable[[EffectExpr, int], str]] = None,
) -> PathDagOp:
    """Derive the ``PathDagOp`` for a desugared ``EffectExpr``."""
    dag = build_path_dag(effect, dag_id, fallthrough=fallthrough)
    return derive_path_dag_op(dag)
