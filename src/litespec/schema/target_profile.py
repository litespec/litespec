# src/litespec/schema/target_profile.py
#
# Implementation module for target_profile.

from __future__ import annotations

from typing import Any, Optional

from litespec.schema.base import LiteSpecModel
from litespec.schema.primitives import Identifier, SemVer


class ABIReference(LiteSpecModel):
    repo: str
    commit: str
    file: str
    hash: str


class TargetProfile(LiteSpecModel):
    name: Identifier
    version: SemVer
    inherits: Optional[Identifier] = None
    supported_phases: list[str] = []
    supported_modules: list[Identifier] = []
    baseline_abi: Optional[ABIReference] = None
    target_architectures: list[str] = []
    target_specific: Optional[dict[str, Any]] = None
    profile_gates_ack: Optional[list[int]] = None
