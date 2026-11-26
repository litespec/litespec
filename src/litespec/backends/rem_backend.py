# src/litespec/backends/rem_backend.py
#
# Rem backend adapter.

from __future__ import annotations

from litespec.backends.backend_protocol import Backend
from litespec.pipeline.pipeline_state import CheckResult


class RemBackend(Backend):
    name = "rem"

    def verify(self, obligation: str) -> CheckResult:
        return self._check(obligation)
