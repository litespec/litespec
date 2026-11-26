# src/litespec/equivalence/composition.py
#
# Implementation module for composition.

from __future__ import annotations

from litespec.pipeline.pipeline_state import CheckResult


def compose(results: list[CheckResult]) -> CheckResult:
    acc = CheckResult()
    for result in results:
        acc = acc.combine(result)
    return acc
