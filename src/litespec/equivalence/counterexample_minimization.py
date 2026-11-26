# src/litespec/equivalence/counterexample_minimization.py
#
# Counterexample minimization.

from __future__ import annotations

from litespec.equivalence.counterexample import Counterexample


def minimize(ce: Counterexample) -> Counterexample:
    """Minimize a counterexample trace."""
    return ce
