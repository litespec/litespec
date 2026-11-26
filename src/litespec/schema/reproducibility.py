# src/litespec/schema/reproducibility.py
#
# Implementation module for reproducibility.

from __future__ import annotations

from pydantic import ConfigDict

from litespec.schema.base import LiteSpecModel


class PipelineReproducibility(LiteSpecModel):
    model_config = ConfigDict(extra="allow")
