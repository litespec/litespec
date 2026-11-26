# src/litespec/schema/ownership_certificate.py
#
# Implementation module for ownership_certificate.

from __future__ import annotations

from typing import Optional

from pydantic import ConfigDict

from litespec.schema.base import LiteSpecModel
from litespec.schema.primitives import Identifier, WitnessArtifact


class OwnershipCertificate(LiteSpecModel):
    model_config = ConfigDict(extra="allow")

    subject: Optional[Identifier] = None
    evidence: Optional[WitnessArtifact] = None
