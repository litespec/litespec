# src/litespec/schema/state_machine_layer.py
#
# State machine layer schema.

from __future__ import annotations

from typing import Any, Optional

from litespec.schema.base import LiteSpecModel
from litespec.schema.enums import ActionContext
from litespec.schema.primitives import Identifier, IntOrConfig


class StateVarRange(LiteSpecModel):
    min_size: Optional[int] = None
    max_size: Optional[IntOrConfig] = None


class StateVar(LiteSpecModel):
    name: Identifier
    type: str
    description: str
    range: Optional[StateVarRange] = None
    default: Optional[Any] = None


class InitPredicate(LiteSpecModel):
    description: str
    expression: str


class Action(LiteSpecModel):
    name: Identifier
    trigger: str
    guard: str
    effect: str  # EffectExpr (serialized; parsed into the LIR AST)
    fairness: Optional[str] = None
    context: ActionContext
    max_stack_depth: Optional[int] = None
    allowed_calls: Optional[list[str]] = None
    requires_params: Optional[list[str]] = None


class StateMachineLayer(LiteSpecModel):
    state_variables: list[StateVar] = []
    init: InitPredicate
    actions: list[Action] = []
    fairness: Optional[str] = None
