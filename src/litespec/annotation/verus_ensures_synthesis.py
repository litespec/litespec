# src/litespec/annotation/verus_ensures_synthesis.py
#
# Verus ``ensures`` synthesis from contract postconditions.

from __future__ import annotations

from litespec.schema.contract_layer import ContractLayer


def synthesize_ensures(contract: ContractLayer) -> list[str]:
    """Emit Verus ``ensures`` clauses from ``contract.postconditions``."""
    return [f"ensures {p.expression}" for p in contract.postconditions]
