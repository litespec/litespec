# tests/integration/test_kernel_user_boundary.py
#
# User/kernel boundary policy conformance (kernel_user_boundary.yaml). The boundary policy is enforced by static guards, mirroring how LiteOS-A differentiates the spaces structurally (repo split + the LOS syscall seam). These tests pin: 1. the kernel tree holds no user-space artifacts (apps/libc/user dirs); 2. the reserved seam layers (syscall_mapping, ipc) stay unused across the requirement corpus until the first syscall is implemented; 3. no per-record space tags exist (the corpus has no user_space/kernel_space record ids; all action contexts are thread/isr/both); 4. the first boundary artifact (the errno ABI) is implemented in vfs-core; 5. the boundary records are contract-only — honestly no LIR (the policy's operational semantics is this guard suite).

from pathlib import Path

from litespec.lir.requirement_lir import generate_requirement_lir
from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
REQ_DIR = TARGET / "spec" / "requirements"
BOUNDARY_SPEC = REQ_DIR / "kernel_user_boundary.yaml"


def _docs():
    return sorted(REQ_DIR.glob("*.yaml"))


def test_no_userspace_artifacts_in_the_kernel_tree():
    # REQ_boundary_policy_001: the repo-level split is the differentiation
    for name in ("apps", "user", "musl", "newlib"):
        assert not (TARGET / name).exists(), f"user-space artifact {name!r} in the kernel tree"
    # post-activation (R162): the seam layer IS the boundary's kernel-side
    # home — the libc layer crate lives there, not a user-space app.
    assert (TARGET / "libc" / "core.rs").exists(), "the libc layer crate is the seam's home"


def test_syscall_seam_layers_reserved_until_first_syscall():
    # REQ_boundary_syscall_001: syscall_mapping/ipc stay unused for now
    for yaml_path in _docs():
        doc = load_litespec(str(yaml_path))
        for spec in doc.specs:
            assert spec.syscall_mapping is None, f"{spec.id}: syscall_mapping used before a syscall exists"
            assert spec.ipc is None, f"{spec.id}: ipc layer used before a syscall exists"


def test_no_per_record_space_tags():
    # REQ_boundary_ctx_001: differentiation is structural, not per-record
    for yaml_path in _docs():
        doc = load_litespec(str(yaml_path))
        for spec in doc.specs:
            assert "user_space" not in spec.id and "kernel_space" not in spec.id, spec.id
            state_machine = spec.state_machine
            if state_machine:
                for action in state_machine.actions:
                    assert action.context in ("thread", "isr", "both"), f"{spec.id}: {action.context}"


def test_errno_abi_is_the_first_boundary_artifact():
    # REQ_boundary_syscall_001: the errno ABI is implemented
    vfs_doc = load_litespec(str(REQ_DIR / "vfs.yaml"))
    assert any(s.id == "REQ_vfs_errno_001" for s in vfs_doc.specs)
    error_rs = (TARGET / "vfs-core" / "src" / "error.rs").read_text()
    assert "pub const fn errno(self) -> u32" in error_rs


def test_boundary_records_are_contract_only_no_lir():
    # honest LIR leverage: the boundary is a policy layer — no LIR actions
    doc = load_litespec(str(BOUNDARY_SPEC))
    assert len(doc.specs) == 4
    for spec in doc.specs:
        assert spec.state_machine is None or not spec.state_machine.actions, spec.id
    results = generate_requirement_lir(TARGET / "spec")
    boundary = [r for r in results if r.module == "kernel_user_boundary"]
    assert boundary and all(r.status == "no_lir" for r in boundary)


def test_boundary_traceability_is_bidirectional():
    # the boundary policy cites the errno ABI (first boundary artifact) and the
    # errno record cites the policy back — house-style cross-referencing
    boundary = load_litespec(str(BOUNDARY_SPEC))
    syscall_note = next(s for s in boundary.specs if s.id == "REQ_boundary_syscall_001").source.context_note
    assert "REQ_vfs_errno_001" in syscall_note
    vfs = load_litespec(str(REQ_DIR / "vfs.yaml"))
    errno_note = next(s for s in vfs.specs if s.id == "REQ_vfs_errno_001").source.context_note
    assert "kernel_user_boundary.yaml" in errno_note
    assert "REQ_boundary_syscall_001" in errno_note
