# src/litespec/backends/smack_backend.py
#
# SMACK backend adapter.

from __future__ import annotations

from litespec.backends.backend_protocol import Backend
from litespec.pipeline.pipeline_state import CheckResult


class SmackBackend(Backend):
    name = "smack"

    def verify(self, obligation: str) -> CheckResult:
        return self._check(obligation)
