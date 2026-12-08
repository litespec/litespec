# tests/integration/test_rhfs.py
#
# RHFS implementation conformance (requirements/rhfs.yaml + its generated LIR). The RHFS kernel-space core (targets/rliteos/rhfs) and the block-bridge crate are implemented per the requirement specs. These tests pin: 1. both crates compile with `-D warnings` (no_std + alloc) in their declared crate names (rliteos-fs-block-bridge, rliteos-rhfs); 2. the contract suite passes (6 tests: config W+R>K rejection, persistent quorum ack, typestate commit ordering, read-repair winner, anti-entropy K-restore, VFS contract through the layer); 3. the generated requirement LIR is load-bearing: every rhfs.yaml action parses, decomposes, has its artifact, and shares its state identifiers (`w_persisted`/`acked`, `r_acks`/`repair_pending`, `committed`, `version`) with the implementation sources.

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.hoare import derive_hoare_decomposition
from litespec.lir.parser import parse_effect
from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
VFS_CORE = REPO / "targets" / "rliteos" / "vfs-core"
BLOCK_BRIDGE = REPO / "targets" / "rliteos" / "block-bridge"
RHFS = REPO / "targets" / "rliteos" / "rhfs"
RHFS_SPEC = REPO / "targets" / "rliteos" / "spec" / "requirements" / "rhfs.yaml"
RHFS_LIR = REPO / "targets" / "rliteos" / "spec" / "requirements" / "lir" / "rhfs"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


@pytest.fixture(scope="module")
def rlibs(tmp_path_factory):
    tmp = tmp_path_factory.mktemp("rhfs")
    vfs = tmp / "libvfs_core.rlib"
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "vfs_core",
        "-D",
        "warnings",
        str(VFS_CORE / "src" / "lib.rs"),
        "-o",
        str(vfs),
    )
    assert r.returncode == 0, r.stderr[:800]
    bridge = tmp / "libblock_bridge.rlib"
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_fs_block_bridge",
        "-D",
        "warnings",
        str(BLOCK_BRIDGE / "src" / "lib.rs"),
        "-o",
        str(bridge),
    )
    assert r.returncode == 0, r.stderr[:800]
    return vfs, bridge


def test_rhfs_crate_compiles(rlibs):
    vfs, bridge = rlibs
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_rhfs",
        "-D",
        "warnings",
        "--extern",
        f"vfs_core={vfs}",
        "--extern",
        f"rliteos_fs_block_bridge={bridge}",
        str(RHFS / "src" / "lib.rs"),
        "-o",
        "/tmp/librhfs_test.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]


def test_rhfs_contract_suite_passes(rlibs):
    vfs, bridge = rlibs
    r = _rustc(
        "--test",
        "-D",
        "warnings",
        "--extern",
        f"vfs_core={vfs}",
        "--extern",
        f"rliteos_fs_block_bridge={bridge}",
        str(RHFS / "src" / "lib.rs"),
        "-o",
        "/tmp/rhfs_tests",
    )
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/rhfs_tests"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout
    assert "test result: ok. 9 passed" in run.stdout


def test_requirement_lir_is_load_bearing_for_rhfs():
    doc = load_litespec(str(RHFS_SPEC))
    source = "\n".join(p.read_text() for p in sorted((RHFS / "src").glob("*.rs")))
    trace = {
        "REQ_rhfs_quorum_001": ["w_persisted", "acked"],
        "REQ_rhfs_quorum_002": ["r_acks", "repair_pending"],
        "REQ_rhfs_typestate_001": ["w_persisted", "committed"],
        "REQ_rhfs_block_001": ["version"],
    }
    for spec in doc.specs:
        state_machine = spec.state_machine
        if state_machine is None or not state_machine.actions:
            continue
        for action in state_machine.actions:
            if action.effect.strip() in ("", "skip"):
                continue
            effect = parse_effect(action.effect)
            result = derive_hoare_decomposition(effect, spec.id)
            assert result.sub_parts, f"{spec.id}: no decomposition"
            assert (RHFS_LIR / f"{spec.id}.lir").exists(), f"{spec.id}: LIR artifact missing"
            for ident in trace.get(spec.id, []):
                assert ident in source, f"{spec.id}: identifier {ident!r} missing from the implementation"
                assert ident in action.effect, f"{spec.id}: identifier {ident!r} missing from its LIR"


def test_rhfs_conforms_to_the_placement_record():
    # REQ_rhfs_placement_001: kernel-space core now, user-space service at R4
    target = REPO / "targets" / "rliteos"
    assert (target / "rhfs" / "src" / "lib.rs").exists(), "rhfs lives in the kernel tree"
    for name in ("apps", "user", "service", "fuse"):
        assert not (target / name).exists(), f"user-space artifact {name!r} present prematurely"
    # post-activation (R162): the libc layer is the seam's kernel-side home
    doc = load_litespec(str(RHFS_SPEC))
    placement = next(s for s in doc.specs if s.id == "REQ_rhfs_placement_001")
    assert placement.verification is not None, "the placement record is enforced"
    assert "FUSE-like" in placement.source.context_note, "the revisit trigger is recorded"
    # the R4 machinery stays dormant: no syscall/ipc layers on any rhfs record
    for spec in doc.specs:
        assert spec.syscall_mapping is None and spec.ipc is None, spec.id
