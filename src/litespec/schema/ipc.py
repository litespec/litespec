# src/litespec/schema/ipc.py
#
# IPC layer schema.

from __future__ import annotations

from typing import Optional

from litespec.schema.base import LiteSpecModel
from litespec.schema.enums import ChannelKind, ChannelOrdering, DoorbellMechanism, OverflowPolicy, SyncKind
from litespec.schema.primitives import Identifier, IntOrConfig


class IPCChannel(LiteSpecModel):
    name: Identifier
    kind: ChannelKind
    capacity: IntOrConfig
    message_type: str  # TypeExpr
    ordering: ChannelOrdering
    overflow_policy: OverflowPolicy


class Doorbell(LiteSpecModel):
    name: Identifier
    mechanism: DoorbellMechanism
    target: Identifier
    semantics: str


class SyncPrimitive(LiteSpecModel):
    name: Identifier
    kind: SyncKind
    semantics: str


class IPCLayer(LiteSpecModel):
    channels: list[IPCChannel] = []
    doorbells: Optional[list[Doorbell]] = None
    synchronization: Optional[list[SyncPrimitive]] = None
