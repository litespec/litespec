# src/litespec/schema/counterexample.py
#
# Counterexample record.

from __future__ import annotations

from typing import Optional

from pydantic import ConfigDict

from litespec.schema.base import LiteSpecModel


class Counterexample(LiteSpecModel):
    model_config = ConfigDict(extra="allow")

    kind: Optional[str] = None
    description: Optional[str] = None
