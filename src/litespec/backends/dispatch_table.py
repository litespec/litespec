# src/litespec/backends/dispatch_table.py
#
# Backend dispatch table.

from __future__ import annotations

from litespec.backends.backend_registry import get_backend
from litespec.pipeline.pipeline_state import CheckResult


def dispatch(obligation: str, tool: str) -> CheckResult:
    """Route an obligation to the named backend and return its ``CheckResult``."""
    return get_backend(tool).verify(obligation)
