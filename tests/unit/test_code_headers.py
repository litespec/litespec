# tests/unit/test_code_headers.py
#
# Enforce the repository code-header convention: every Python source file
# starts with ``# <path-from-repo-root>``, a blank comment line, and a
# ``# <description>`` line. Package ``__init__.py`` and ``__main__.py`` files
# are exempt (no header required).

from pathlib import Path

REPO = Path(__file__).resolve().parents[2]


def _python_files():
    for base in ("src/litespec", "tests", "scripts"):
        base_path = REPO / base
        if base_path.is_dir():
            # __init__.py and __main__.py are exempt from the header convention
            for p in base_path.rglob("*.py"):
                if "__pycache__" not in p.parts and p.name not in ("__init__.py", "__main__.py"):
                    yield p


def test_every_python_file_carries_the_repo_header():
    checked = 0
    for path in _python_files():
        lines = path.read_text(encoding="utf-8").splitlines()
        rel = path.relative_to(REPO).as_posix()
        # a shebang may precede the header (scripts only)
        offset = 1 if lines and lines[0].startswith("#!") else 0
        assert len(lines) >= offset + 3, f"{path}: too short for a header"
        assert lines[offset] == f"# {rel}", f"{path}: header path line mismatch"
        assert lines[offset + 1] == "#", f"{path}: header separator line missing"
        assert lines[offset + 2].startswith("# ") and len(lines[offset + 2]) > 2, (
            f"{path}: header description line missing"
        )
        checked += 1
    assert checked > 100, "expected the full source tree to be covered"
