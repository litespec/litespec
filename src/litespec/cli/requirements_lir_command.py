# src/litespec/cli/requirements_lir_command.py
#
# ``requirements-lir`` command: generate LIR artifacts from requirement specs.

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from litespec.lir.requirement_lir import generate_requirement_lir
from litespec.targets import isir_output_dir, load_target, resolve_target


def requirements_lir_command(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="litespec requirements-lir",
        description="Generate deterministic LIR artifacts from every requirement spec action (spec/requirements/lir/<module>/<req>.lir)",
    )
    parser.add_argument("--target", default=None, help="target requirements name (config/targets/<name>.yaml)")
    parser.add_argument("--out", default=None, help="output root (default: <spec>/requirements/lir)")
    args = parser.parse_args(argv)

    target_cfg = load_target(resolve_target(args.target))
    spec_dir = isir_output_dir(target_cfg)
    out_dir = Path(args.out) if args.out else None
    results = generate_requirement_lir(spec_dir, out_dir)

    ok = [r for r in results if r.status == "ok"]
    no_lir = [r for r in results if r.status == "no_lir"]
    errors = [r for r in results if r.status == "error"]
    print(f"requirements-lir: {len(ok)} generated, {len(no_lir)} contract-only (no LIR), {len(errors)} errors")
    for r in errors:
        print(f"  ERROR {r.module}/{r.requirement}: {r.detail}", file=sys.stderr)
    if out_dir is not None or ok:
        for r in ok:
            print(f"  {r.path}")
    return 1 if errors else 0
