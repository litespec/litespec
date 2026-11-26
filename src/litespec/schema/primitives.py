# src/litespec/schema/primitives.py
#
# Leaf records and type aliases shared across the LiteSpec wire format.

from __future__ import annotations

from typing import Literal, Optional, Union

from pydantic import Field

from litespec.schema.base import LiteSpecModel

Identifier = str
SpecId = str
SemVer = str
NodeId = str
SymbolicVar = str
LabelPath = list[str]
Value = Union[bool, int, str, float, list["Value"], dict[str, "Value"]]
Bound = Union[int, Literal["unbounded"]]


class Predicate(LiteSpecModel):
    expression: str
    description: str
    formal_lang: Optional[str] = None
    name: Optional[Identifier] = None


class WitnessArtifact(LiteSpecModel):
    kind: Literal["proof", "counterexample", "trace", "report"]
    uri: str
    hash: str


class LIRNodeRef(LiteSpecModel):
    function: Identifier
    node_id: Identifier


class ConfigExpr(LiteSpecModel):
    arithmetic_class: Literal["linear", "nonlinear"]
    expression: str


IntOrConfig = Union[int, ConfigExpr]


class HashBinding(LiteSpecModel):
    field: str
    value: Optional[str] = None
    symbolic_ref: Optional[WitnessArtifact] = None
    notes: Optional[str] = None


class HashBindingsBlock(LiteSpecModel):
    bindings: list[HashBinding] = []


class GrammarImport(LiteSpecModel):
    terminal: Identifier
    source: str
    description: str


class PropertyRef(LiteSpecModel):
    kind: Literal["explicit", "injected"]
    property: Optional[str] = None
    expr: Optional[str] = None
    check_id: Optional[str] = None
    tier: Optional[str] = None


class ConsequenceStep(LiteSpecModel):
    direction: Literal["weaken_pre", "strengthen_post"]
    from_: Optional[Predicate] = Field(default=None, alias="from")
    to: Optional[Predicate] = None
    evidence: Optional[WitnessArtifact] = None
