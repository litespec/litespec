# src/litespec/schema/abstraction_block.py
#
# Abstraction layer records.

from __future__ import annotations

from typing import Optional

from litespec.schema.base import LiteSpecModel
from litespec.schema.enums import AbstractionLayerId, DecreaseMode, FunctionTechnique
from litespec.schema.primitives import Identifier, SpecId, WitnessArtifact


class AbstractionRelation(LiteSpecModel):
    name: Identifier
    source: str  # "LIR" | Identifier
    target: str  # "ISIR" | Identifier
    map_expr: str
    totality: bool
    notes: Optional[str] = None


class AbstractionLayer(LiteSpecModel):
    id: AbstractionLayerId
    name: str
    derived: bool
    derivation: str
    soundness: str


class ISIRTarget(LiteSpecModel):
    isir_id: SpecId
    transition_ref: Identifier
    signal_scope: list[Identifier] = []


class RankWitness(LiteSpecModel):
    function: str
    decreases_on: DecreaseMode
    evidence: WitnessArtifact


class DialectStack(LiteSpecModel):
    dialects: list[str] = []
    passes: list[str] = []
    pipeline_ref: str


class AbstractionBlock(LiteSpecModel):
    relation: AbstractionRelation
    layers: list[AbstractionLayerId] = []
    refinement_target: ISIRTarget
    rank_witness: Optional[RankWitness] = None
    dialect_stack: Optional[DialectStack] = None
    function_technique: Optional[FunctionTechnique] = None
