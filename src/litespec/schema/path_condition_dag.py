# src/litespec/schema/path_condition_dag.py
#
# Path-condition DAG and PathDagOp records.

from __future__ import annotations

from typing import Optional

from litespec.schema.base import LiteSpecModel
from litespec.schema.enums import PathNodeKind
from litespec.schema.primitives import Identifier, NodeId, Predicate, SymbolicVar


class PathNode(LiteSpecModel):
    node_id: NodeId
    indicator: SymbolicVar
    parent: Optional[NodeId] = None
    guard: Predicate
    kind: PathNodeKind


class PathConditionDAG(LiteSpecModel):
    dag_id: Identifier
    nodes: list[PathNode] = []
    root: NodeId


class PathDagOp(LiteSpecModel):
    dag_id: Identifier
    root: NodeId
    indicator_naming: str
    canonical_hash: str
    derived_smt2_hash: str
    nodes: list[PathNode] = []


class PathDAGSerialization(LiteSpecModel):
    representation: str = "dag"
    dag_serialization: str  # "inline" | "embedded" | "external"
    external_format: Optional[str] = None


class PathDAGArtifact(LiteSpecModel):
    canonical_format: str = "smt-lib2"
    smt2_form_hash: str
    clause_order: str = "topological_parent_before_child"
    indicator_naming: str
    file_uri: Optional[str] = None


class InlineAxiomStream(LiteSpecModel):
    kind: str = "inline"
    axioms: list[str] = []
    smt2_form_hash: str
    indicator_naming: str
