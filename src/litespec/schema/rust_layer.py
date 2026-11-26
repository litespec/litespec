# src/litespec/schema/rust_layer.py
#
# Implementation module for rust_layer.

from __future__ import annotations

from typing import Optional

from pydantic import ConfigDict

from litespec.schema.base import LiteSpecModel
from litespec.schema.primitives import Identifier


class RustLayer(LiteSpecModel):
    model_config = ConfigDict(extra="allow")

    name: Optional[Identifier] = None
    kind: Optional[str] = None
