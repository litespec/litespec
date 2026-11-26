# src/litespec/schema/verification_layer.py
#
# Implementation module for verification_layer.

from __future__ import annotations

from typing import Optional

from pydantic import Field

from litespec.schema.base import LiteSpecModel
from litespec.schema.enums import (
    CapabilityKind,
    ObligationKind,
    PropertyKind,
    VerificationStatus,
    VerifyLevel,
    VerifyTool,
)
from litespec.schema.primitives import Identifier, WitnessArtifact


class CapabilityContractRef(LiteSpecModel):
    name: Identifier
    kind: CapabilityKind
    contract_expr: str
    description: str
    evidence: Optional[WitnessArtifact] = None


class VerifyTarget(LiteSpecModel):
    tool: VerifyTool
    level: VerifyLevel
    description: str
    capabilities: Optional[list[CapabilityContractRef]] = None
    verification_status: VerificationStatus


class Property(LiteSpecModel):
    property: PropertyKind
    expression: str
    scope: Optional[str] = None


class RefinementObligation(LiteSpecModel):
    id: str
    from_: str = Field(alias="from")
    to: str
    tool: str
    obligation: str
    discharge_strategy: str
    abstraction_ref: Optional[str] = None
    decomposition_ref: Optional[str] = None


class ProofObligation(LiteSpecModel):
    id: Identifier
    obligation_kind: ObligationKind
    statement: str
    path_dag_ref: Optional[Identifier] = None
    backend: VerifyTool
    tactic_hints: Optional[list[str]] = None


class VerificationLayer(LiteSpecModel):
    targets: list[VerifyTarget] = []
    properties: list[Property] = []
    refinement: list[RefinementObligation] = []
    proof_obligations: Optional[list[ProofObligation]] = None
