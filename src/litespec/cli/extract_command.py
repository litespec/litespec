# src/litespec/cli/extract_command.py
#
# ``extract`` command: C → LIR extraction.

from __future__ import annotations

import argparse
import sys

from litespec.extraction import collect_loop_analyses, extract_function
from litespec.extraction.c_parser import parse_c
from litespec.extraction.c_translation_unit import functions


def extract_command(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="litespec extract", description="Extract C to LIR")
    parser.add_argument("file", help="path to a .c file")
    parser.add_argument(
        "--dump-lir", metavar="PATH", default=None, help="write the LIR dump (litespec-lir/1 JSON) to PATH"
    )
    args = parser.parse_args(argv)

    with open(args.file, "rb") as fh:
        source = fh.read()

    tu = parse_c(source)
    fns = functions(tu)
    if not fns:
        print(f"no functions found in {args.file}", file=sys.stderr)
        return 1

    from litespec.lir.lir_json import dumps_effect

    for cfn in fns:
        fn = extract_function(source, cfn.name)
        loops = collect_loop_analyses(fn.effect, fn.name)
        print(f"# {fn.name} -> {fn.return_type}")
        print(f"  parameters: {[(n, t) for n, t in fn.parameters]}")
        print(f"  state_vars: {fn.state_vars}")
        print(f"  loops: {[str(l.loop_kind) for l in loops]}")
        print("  effect (litespec-lir/1 JSON):")
        for line in dumps_effect(fn.effect).rstrip().splitlines():
            print(f"    {line}")
        print()
    if args.dump_lir is not None:
        import json
        from pathlib import Path

        from litespec.lir.lir_dump import dump_lir
        from litespec.type_mapping import default_type_model

        tm = default_type_model()
        documents = [
            dump_lir(
                extract_function(source, cfn.name),
                word_bits=tm.word_bits,
                type_model="default",
                source_file=args.file,
            )
            for cfn in fns
        ]
        Path(args.dump_lir).write_text(
            json.dumps(documents if len(documents) > 1 else documents[0], indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
        print(f"dumped LIR to {args.dump_lir}")
    return 0
