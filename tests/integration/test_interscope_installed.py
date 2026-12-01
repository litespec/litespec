# tests/integration/test_interscope_installed.py
#
# End-to-end tests against the *installed* InterScope clone (skipped when absent). These cover the real integration boundary: LiteSpec's client invokes the clone's own venv/python with the right cwd and PYTHONPATH, and the committed .isir artifacts are accepted by InterScope's parser + JSON schema (the dry-run path).

from pathlib import Path

import pytest

from litespec.interscope.client import interscope_available, run_interscope

REPO = Path(__file__).resolve().parents[2]

pytestmark = pytest.mark.skipif(
    not interscope_available(), reason="InterScope not installed (./install.sh --interscope)"
)


def _artifact(name: str) -> Path:
    p = REPO / "targets" / "rliteos" / "spec" / name
    assert p.exists(), f"missing artifact {name}"
    return p


@pytest.mark.parametrize(
    "name",
    [
        "kernel_mm/LOS_MemAlloc.isir",
        "kernel_mm/LOS_MemFree.isir",
        "kernel_mm/LOS_MemAllocAlign.isir",
        "kernel_sched/LOS_Schedule.isir",
        "kernel_ipc/LOS_QueueWrite.isir",
        "kernel_pm/LOS_PmSuspend.isir",
        "kernel_vm/LOS_ArchMmuQuery.isir",
    ],
)
def test_client_dry_run_accepts_artifact(name):
    result = run_interscope(["--verify", str(_artifact(name)), "--dry-run"])
    assert result.exit_code == 0, result.stderr
    assert "valid" in (result.stdout + result.stderr).lower()


def test_installed_clone_has_a_git_head():
    # No pin is recorded anymore: the clone itself is authoritative.
    import subprocess

    from litespec.interscope.config import interscope_root

    result = subprocess.run(["git", "rev-parse", "HEAD"], capture_output=True, text=True, cwd=interscope_root())
    assert result.returncode == 0, result.stderr
    assert result.stdout.strip()


def test_client_verify_acl2_never_pretends_without_evidence():
    # Exit 0 is acceptable only with proof evidence; otherwise the run must
    # report skipped actions (treated as failure) or fail at toolchain/LLM
    # init. With the UF mechanism LOS_Schedule proves cleanly (exit 0,
    # "All properties hold"); a design with residual gaps still exits nonzero.
    result = run_interscope(
        ["--verify", str(_artifact("kernel_sched/LOS_Schedule.isir")), "--backend", "acl2", "--no-llm"]
    )
    combined = result.stdout + result.stderr
    if result.exit_code == 0:
        assert "All properties hold" in combined, combined
    else:
        assert "Skipping action" in combined or "Failed to initialize" in combined, combined


def test_interscope_cli_available_via_venv_python():
    # the installed clone's own venv python runs the CLI module
    from litespec.interscope.client.base import _venv_python
    from litespec.interscope.config import interscope_root

    python = _venv_python(Path(interscope_root()))
    assert python is not None and Path(python).exists()
