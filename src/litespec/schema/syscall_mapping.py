# src/litespec/schema/syscall_mapping.py
#
# Implementation module for syscall_mapping.

from __future__ import annotations

from litespec.schema.base import LiteSpecModel
from litespec.schema.primitives import Identifier


class SyscallMapping(LiteSpecModel):
    syscall: str
    handler: Identifier
    arguments: list[str] = []
    return_semantics: str
    error_codes: list[str] = []
