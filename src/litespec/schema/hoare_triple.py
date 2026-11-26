# src/litespec/schema/hoare_triple.py
#
# Implementation module for hoare_triple.

from __future__ import annotations

from typing import Optional

from litespec.schema.base import LiteSpecModel
from litespec.schema.enums import ControlFlow, HoareRuleKind, PredicateRefKind, PredicateRefOwner, TripleRefRole
from litespec.schema.primitives import ConsequenceStep, Identifier, LIRNodeRef, NodeId, Predicate


class HoareTripleRef(LiteSpecModel):
    sub_part: Identifier
    role: TripleRefRole


class PredicateRef(LiteSpecModel):
    owner: PredicateRefOwner
    owner_ref: Identifier
    kind: PredicateRefKind
    ref: Identifier


class HoareRuleRef(LiteSpecModel):
    rule: HoareRuleKind
    premise_refs: list[HoareTripleRef] = []
    intermediate_ref: Optional[PredicateRef] = None
    conclusion_ref: HoareTripleRef


class ControlFlowSet(LiteSpecModel):
    members: list[ControlFlow] = []


class HoareTriple(LiteSpecModel):
    sub_part_ref: Identifier
    command_ref: LIRNodeRef
    pre: Predicate
    post: Predicate
    rule: HoareRuleRef
    callee: Optional[Identifier] = None
    arguments: Optional[list[str]] = None
    consequence: Optional[list[ConsequenceStep]] = None
    exit_state: Optional[ExitState] = None
    control_flow: ControlFlowSet = ControlFlowSet()


class ParentHoareTriple(LiteSpecModel):
    command_ref: LIRNodeRef
    pre: Predicate
    post: Predicate
    rule: HoareRuleRef
    consequence: Optional[list[ConsequenceStep]] = None
    exit_state: Optional[ExitState] = None
    control_flow: ControlFlowSet = ControlFlowSet()
    path_ref: Optional[NodeId] = None


from litespec.schema.exit_state import ExitState

HoareTriple.model_rebuild()
ParentHoareTriple.model_rebuild()
