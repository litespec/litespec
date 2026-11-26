# src/litespec/schema/configuration_layer.py
#
# Configuration layer schema.

from __future__ import annotations

from typing import Any, Optional

from litespec.schema.base import LiteSpecModel
from litespec.schema.enums import ConfigOperator, ConfigScope, ConfigSeverity, ConfigType
from litespec.schema.primitives import Identifier


class Range(LiteSpecModel):
    min: int
    max: int
    unit: Optional[str] = None


class ConfigCondition(LiteSpecModel):
    parameter: Identifier
    operator: ConfigOperator
    value: Any


class RuntimeAPI(LiteSpecModel):
    getter: str
    setter: Optional[str] = None


class ConfigParameter(LiteSpecModel):
    name: Identifier
    display_name: str
    type: ConfigType
    default: Any
    range: Optional[Range] = None
    values: Optional[list[str]] = None
    pattern: Optional[str] = None
    description: str
    depends_on: Optional[list[ConfigCondition]] = None
    conflicts: Optional[list[ConfigCondition]] = None
    scope: ConfigScope
    module_ref: Optional[Identifier] = None
    runtime_api: Optional[RuntimeAPI] = None
    tags: Optional[list[str]] = None
    deprecated: Optional[bool] = None


class ConfigGroup(LiteSpecModel):
    name: Identifier
    display_name: str
    description: str
    parameters: list[Identifier] = []
    visible_when: Optional[list[ConfigCondition]] = None
    collapsed: Optional[bool] = None


class ConfigConstraint(LiteSpecModel):
    name: Identifier
    description: str
    expression: str
    severity: ConfigSeverity


class ConfigPreset(LiteSpecModel):
    name: Identifier
    display_name: str
    description: str
    parameters: dict[Identifier, Any] = {}
    inherits: Optional[Identifier] = None


class ConfigDefaults(LiteSpecModel):
    base: Optional[Identifier] = None
    overrides: Optional[dict[Identifier, Any]] = None
    profile: Optional[str] = None


class ConfigurationLayer(LiteSpecModel):
    parameters: list[ConfigParameter] = []
    groups: Optional[list[ConfigGroup]] = None
    defaults: Optional[ConfigDefaults] = None
    constraints: Optional[list[ConfigConstraint]] = None
    presets: Optional[list[ConfigPreset]] = None
