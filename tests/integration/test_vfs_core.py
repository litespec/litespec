# tests/integration/test_vfs_core.py
#
# VFS implementation conformance (requirements/vfs.yaml + its generated LIR). The vfs-core crate is implemented under targets/rliteos/vfs-core per the requirement specs. These tests pin: 1. the crate compiles with `-D warnings` (no_std + alloc); 2. the rliteos-vfs-test contract suite passes (7 tests: open/fd uniqueness, read offset advance, close/free, errno ABI, mount/unmount, path normalization, the full contract gate through the VFS layer); 3. the generated requirement LIR is load-bearing: every vfs.yaml action parses, decomposes, has its artifact, and shares its state identifiers (`fds`, `fd`, `offset`) with the implementation sources.

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.hoare import derive_hoare_decomposition
from litespec.lir.parser import parse_effect
from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
VFS_CORE = REPO / "targets" / "rliteos" / "vfs-core"
VFS_SPEC = REPO / "targets" / "rliteos" / "spec" / "requirements" / "vfs.yaml"
VFS_LIR = REPO / "targets" / "rliteos" / "spec" / "requirements" / "lir" / "vfs"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_vfs_core_compiles():
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "vfs_core",
        "-D",
        "warnings",
        str(VFS_CORE / "src" / "lib.rs"),
        "-o",
        "/tmp/libvfs_core_test.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]


def test_rliteos_vfs_test_suite_passes():
    r = _rustc("--test", "-D", "warnings", str(VFS_CORE / "src" / "lib.rs"), "-o", "/tmp/vfs_core_tests")
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/vfs_core_tests"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout
    assert "test result: ok. 7 passed" in run.stdout


def test_requirement_lir_is_load_bearing_for_vfs():
    doc = load_litespec(str(VFS_SPEC))
    source = "\n".join(p.read_text() for p in sorted((VFS_CORE / "src").glob("*.rs")))
    trace = {
        "REQ_vfs_open_001": ["fds", "fd"],
        "REQ_vfs_read_001": ["offset"],
        "REQ_vfs_close_001": ["fds"],
        "REQ_vfs_seek_001": ["offset"],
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
            assert (VFS_LIR / f"{spec.id}.lir").exists(), f"{spec.id}: LIR artifact missing"
            for ident in trace.get(spec.id, []):
                assert ident in source, f"{spec.id}: identifier {ident!r} missing from the implementation"
                assert ident in action.effect, f"{spec.id}: identifier {ident!r} missing from its LIR"
