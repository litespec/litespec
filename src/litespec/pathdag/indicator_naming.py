# src/litespec/pathdag/indicator_naming.py
#
# Canonical path-DAG indicator naming.

from __future__ import annotations

INDICATOR_NAMING_LITERAL = "p_<dag_id>_<i>_by_stable_topological_order"


def indicator_for(dag_id: str, index: int) -> str:
    """The actual indicator string for the node at ``index`` (``indicator_of``)."""
    return f"p_{dag_id}_{index}"
