# tests/integration/test_ramfs.py
#
# ramfs implementation conformance (requirements/ramfs.yaml + its generated LIR). The ramfs crate is implemented under targets/rliteos/ramfs (kernel space, per REQ_ramfs_placement_001) on top of vfs-core. These tests pin: 1. the crate compiles with `-D warnings` against vfs_core; 2. the contract suite passes (3 tests: size accounting + ENOSPC cap, unlink reclamation, the FileSystem contract through the VFS layer); 3. the generated requirement LIR is load-bearing: the ramfs actions parse, decompose, have artifacts, and share their state identifiers (`size`, `total_size`, `entries`) with the implementation sources.

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.hoare import derive_hoare_decomposition
from litespec.lir.parser import parse_effect
from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
VFS_CORE = REPO / "targets" / "rliteos" / "vfs-core"
RAMFS = REPO / "targets" / "rliteos" / "ramfs"
RAMFS_SPEC = REPO / "targets" / "rliteos" / "spec" / "requirements" / "ramfs.yaml"
RAMFS_LIR = REPO / "targets" / "rliteos" / "spec" / "requirements" / "lir" / "ramfs"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


@pytest.fixture(scope="module")
def vfs_core_rlib(tmp_path_factory):
    out = tmp_path_factory.mktemp("vfs") / "libvfs_core.rlib"
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "vfs_core",
        "-D",
        "warnings",
        str(VFS_CORE / "src" / "lib.rs"),
        "-o",
        str(out),
    )
    assert r.returncode == 0, r.stderr[:800]
    return out


def test_ramfs_compiles(vfs_core_rlib):
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "ramfs",
        "-D",
        "warnings",
        "--extern",
        f"vfs_core={vfs_core_rlib}",
        str(RAMFS / "src" / "lib.rs"),
        "-o",
        "/tmp/libramfs_test.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]


def test_ramfs_contract_suite_passes(vfs_core_rlib):
    r = _rustc(
        "--test",
        "-D",
        "warnings",
        "--extern",
        f"vfs_core={vfs_core_rlib}",
        str(RAMFS / "src" / "lib.rs"),
        "-o",
        "/tmp/ramfs_tests",
    )
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/ramfs_tests"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout
    assert "test result: ok. 3 passed" in run.stdout


def test_requirement_lir_is_load_bearing_for_ramfs():
    doc = load_litespec(str(RAMFS_SPEC))
    source = "\n".join(p.read_text() for p in sorted((RAMFS / "src").glob("*.rs")))
    trace = {
        "REQ_ramfs_write_001": ["size", "total_size"],
        "REQ_ramfs_unlink_001": ["entries", "total_size", "size"],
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
            assert (RAMFS_LIR / f"{spec.id}.lir").exists(), f"{spec.id}: LIR artifact missing"
            for ident in trace.get(spec.id, []):
                assert ident in source, f"{spec.id}: identifier {ident!r} missing from the implementation"
                assert ident in action.effect, f"{spec.id}: identifier {ident!r} missing from its LIR"
