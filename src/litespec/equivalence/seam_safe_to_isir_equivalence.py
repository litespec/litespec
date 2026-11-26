# src/litespec/equivalence/seam_safe_to_isir_equivalence.py
#
# Seam Safe↔ISIR equivalence via α.

from __future__ import annotations

from litespec.equivalence.proof_system import check_seam
from litespec.pipeline.pipeline_state import CheckResult

SEAM = "safe_to_isir"
RELATION = "refinement_only"


def check(
    safe: object | None = None, isir: object | None = None, lir: object | None = None, name: str | None = None
) -> CheckResult:
    return check_seam(SEAM, RELATION, (safe, isir, (lir, name)))
