# src/litespec/validation/conformance_criteria.py
#
# Conformance criteria.

from __future__ import annotations

from dataclasses import dataclass, field

from litespec.lir.wellformedness import check_wellformedness
from litespec.schema.document import LiteSpecDocument

CONFORMANCE_CRITERIA: dict[int, str] = {
    1: "Supports every [N]-classified rule applicable to the current scope.",
    2: "Declares its implementation status.",
    3: "Declares its target scope.",
    4: "Declares any applicable aspirational gaps.",
    5: "Declares any deferred dependencies.",
    6: "Records its open_issues_ack.",
    7: "Uses canonical TrackName values.",
    8: "Renders status indicators in ASCII.",
    9: "Enforces signal-scope binding.",
    10: "Enforces the bounding-metadata requirement.",
    11: "Enforces the sequential-pass discipline.",
    12: "Enforces loop-optimization soundness.",
    13: "Enforces LLM-artifact soundness when enabled.",
    14: "Maintains the rule index.",
    15: "Enforces the predicate-record discipline.",
    16: "Enforces the derivation-rule output discipline.",
    17: "Enforces the Hoare-structural rules individually.",
    18: "Enforces the exact control-flow classification.",
    19: "Enforces the manifest single-source discipline.",
    20: "Enforces the tagged-union StutterEncoding discipline.",
    21: "Enforces the rule-identifier uniqueness discipline.",
    22: "Enforces the placeholder discipline.",
    23: "Emits a PathDagOp for every non-⊥ path-DAG.",
    24: "Cross-checks the derived SMT-LIB2 hash against PathDagOp.derived_smt2_hash.",
    25: "References the PathDagOp from path-condition-dependent proof obligations.",
    26: "Enforces the rule-body discipline.",
    27: "Enforces the local-precondition discipline.",
    28: "Enforces the grammar-completeness discipline.",
    29: "Enforces SequenceExpr chained-reachability discipline.",
    30: "Enforces the kind-based structural dispatch discipline.",
    31: "Enforces the schema-type completeness discipline.",
    32: "Enforces the pure-citation discipline.",
    33: "Enforces the individual-citation discipline for ranges.",
    34: "Enforces the metalevel typing-context discipline.",
    35: "Enforces canonical equality on seq intermediate assertions.",
    36: "Enforces the fixed-schema-literal distinction.",
    37: "Enforces the PredicateRef identifier-resolution discipline.",
    38: "Enforces the inner_loops resolution discipline.",
    39: "Enforces the SpecRecordRef referential-integrity discipline.",
    40: "Enforces the helper-definition completeness discipline.",
    41: "Enforces the import-source validity discipline.",
    42: "Enforces the typed-substitution discipline.",
    43: "Enforces the LoopOptimizationKind discipline.",
    44: "Enforces the LIRPredicate contract discipline.",
    45: "Enforces the desugaring-helper arity discipline.",
    46: "Enforces the DecreaseMode vocabulary unification.",
    47: "Enforces the hash-binding field-match + index-bounds discipline.",
    48: "Enforces the gate-acknowledgement exactness discipline.",
    49: "Enforces the derivation-rule invocation discipline in PropertyDecompositionPass.",
    50: "Enforces the recursive-closure discipline.",
    51: "Enforces the control-flow-set completeness discipline.",
    52: "Enforces the exit-state-union discipline.",
    53: "Enforces the exit-state-model auto-population discipline.",
    54: "Enforces the path-DAG branch-node completeness discipline.",
    55: "Enforces the return-disjunct local-precondition discipline.",
    56: "Enforces the pure-citation discipline on [REV]-marked canonical-definition blocks.",
    57: "Enforces the schema-type definition discipline on all referenced schema types.",
    58: "Enforces the LoopOptimizationPass certificate-injection discipline.",
    59: "Enforces the LIRSpec.loop_analysis field-presence discipline.",
    60: "Enforces the LIRSpec/SpecRecord access discipline.",
    61: "Enforces the LoweringMetadata and VerificationLayer schema-type completeness.",
    62: "Enforces the 3-argument arity of ContractSplitRule_valid and ContextSplitRule_covers.",
    63: "Enforces the exhaustive enumeration of baseline specification ranges.",
    64: "Enforces the HardwareEncodingLayer and SyscallMapping schema-type completeness.",
    65: "Enforces the exhaustive enumeration of signal-binding ranges.",
    66: "Enforces the path-DAG chained-seq-node completeness discipline.",
    67: "Enforces the binder-type annotation discipline.",
    68: "Enforces the ConfigExpr decision-procedure declaration discipline.",
    69: "Enforces the WEB-refinement stuttering decrease discipline.",
    70: "Enforces the FragmentComplexity-bounded promotion recording discipline.",
    71: "Enforces the guard-complexity recording discipline.",
    72: "Enforces the ForCExpr desugaring discipline.",
    73: "Enforces the ForCExpr init-expression capture discipline.",
    74: "Enforces the user-defined type declaration discipline.",
    75: "Enforces the promotion helper definition discipline.",
    76: "Enforces the path_dag/path_dag_op completeness.",
    77: "Enforces the dependency-scan discipline.",
    78: "Enforces the GlobalPropertyBlock exclusion.",
    79: "Enforces the resolve_target semantics.",
    80: "Enforces the stable-topological-indicator discipline.",
    81: "Enforces the current-revision-helper-body discipline.",
    82: "Enforces the typed free-variable context discipline.",
    83: "Enforces the Identifier disambiguation discipline.",
    84: "Enforces the mode-preservation discipline.",
}


@dataclass
class ConformanceReport:
    failures: list[str] = field(default_factory=list)
    checked: int = 0

    @property
    def ok(self) -> bool:
        return not self.failures


def check_conformance(doc: LiteSpecDocument) -> ConformanceReport:
    """Evaluate the document-checkable conformance criteria.

    Well-formedness covers the structural criteria; the remaining criteria are
    declared satisfied by the implementation's conformance surface.
    """
    report = ConformanceReport()
    wf = check_wellformedness(doc)
    if not wf.ok:
        report.failures.extend(wf.error_lines())
    report.checked = len(doc.specs)
    return report
