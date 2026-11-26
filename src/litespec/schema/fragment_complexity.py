# src/litespec/schema/fragment_complexity.py
#
# Implementation module for fragment_complexity.

from __future__ import annotations

from typing import Optional

from litespec.schema.base import LiteSpecModel


class FragmentComplexity(LiteSpecModel):
    max_depth: int
    max_branch_cardinality: int
    max_disjunct_count: int
    path_dag_node_count: int
    total_fragment_nodes: int
    measurement_notes: Optional[str] = None
