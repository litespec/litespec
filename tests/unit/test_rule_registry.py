# tests/unit/test_rule_registry.py
#
# rule registry decorators.

from litespec.rules import derivation_rule, registry, rule


def test_rule_registration():
    @rule("sample_rule", "N", failure_mode="abi_entry_unbound")
    def abi_entry_coverage(spec):
        return True

    r = registry.get("sample_rule")
    assert r is not None
    assert r.classification == "N"
    assert r.failure_mode == "abi_entry_unbound"
    assert not r.is_derivation


def test_derivation_rule_registration():
    @derivation_rule("sample_derivation", "N")
    def derive_spec_id(spec):
        return spec.id

    r = registry.get("sample_derivation")
    assert r is not None
    assert r.is_derivation


def test_by_classification():
    norms = registry.by_classification("N")
    assert any(r.id == "sample_rule" for r in norms)
