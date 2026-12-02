# src/litespec/cli/emit_isir_command.py
#
# ``emit-isir`` command: extract C → emit ``.isir`` files.

from __future__ import annotations

import argparse
import sys

from litespec.extraction import attach_contract, extract_function, parse_c
from litespec.extraction.c_translation_unit import functions
from litespec.extraction.type_modeling import c_param_to_type_expr
from litespec.interscope.isir import dumps_isir, emit_isir_module, validate_isir
from litespec.targets import isir_output_dir, load_target, resolve_target


def emit_isir_command(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="litespec emit-isir", description="Emit .isir files from C")
    parser.add_argument("file", help="path to a .c file")
    parser.add_argument("function", nargs="?", help="function name (default: all)")
    parser.add_argument("--target", default=None, help="target requirements name (config/targets/<name>.yaml)")
    parser.add_argument(
        "--dump-lir",
        default=True,
        action=argparse.BooleanOptionalAction,
        help="write the extracted LIR next to each .isir as <fn>.lir + manifest (default: on)",
    )
    args = parser.parse_args(argv)

    target_cfg = load_target(resolve_target(args.target))
    out_base = isir_output_dir(target_cfg)

    with open(args.file, "rb") as fh:
        source = fh.read()

    # Register the struct word-offset tables so Field/Deref/Index accesses render
    # as (mem_read/mem_write mem …) with real offsets instead of raw reprs. The
    # .c's quoted #include headers are parsed too — struct typedefs live there.
    from litespec.lowering.port_module import register_struct_layout

    extra_headers: list[bytes] = []
    if args.file:
        from pathlib import Path as _P

        _src_dir = _P(args.file).resolve().parent
        _include_names: set[str] = set()

        def _collect_includes(node) -> set[str]:
            for child in node.named_children:
                if child.type == "preproc_include" and child.named_children:
                    path_node = child.named_children[0]
                    text = path_node.text.decode() if isinstance(path_node.text, bytes) else path_node.text
                    if text and not text.startswith("<"):
                        _include_names.add(text.strip('"'))
                _collect_includes(child)
            return _include_names

        from glob import glob as _glob

        # System headers the word model needs struct layouts from (Path A's
        # sys/uio.h case): the include resolver falls back to built-in typedef
        # text when the header exists outside third_party/liteos.
        system_typedefs = {
            "sys/uio.h": b"typedef struct { void *iov_base; size_t iov_len; } iovec;",
            "los_process_pri.h": (
                b"typedef struct { UINT32 userID; UINT32 effUserID; UINT32 gid; "
                b"UINT32 effGid; UINT32 groupNumber; UINT32 groups[1]; } User;"
            ),
        }

        def _resolve_include(name: str) -> bytes | None:
            candidates = [str(_src_dir / name)] + sorted(_glob(f"third_party/liteos/**/{name}", recursive=True))
            for candidate in candidates:
                if _P(candidate).is_file():
                    return _P(candidate).read_bytes()
            return system_typedefs.get(name)

        # Transitive resolution (bounded): the .c's headers pull their own
        # quoted includes (Path A's vnode.h case), up to a depth of 3.
        pending: list[bytes] = [source]
        seen: set[str] = set()
        for _ in range(3):
            batch = pending
            pending = []
            for text in batch:
                for name in sorted(_collect_includes(parse_c(text))):
                    if name in seen:
                        continue
                    seen.add(name)
                    resolved = _resolve_include(name)
                    if resolved is not None:
                        extra_headers.append(resolved)
                        pending.append(resolved)

    register_struct_layout(source, extra_sources=extra_headers or None)

    # Provenance recorded in the LIR dump: the word width of the model extraction
    # actually uses (emit-isir extracts with the default type model).
    from litespec.type_mapping import default_type_model

    tm_default = default_type_model()

    fns = [f for f in functions(parse_c(source))]
    if args.function:
        fns = [f for f in fns if f.name == args.function]

    for cfn in fns:
        module = target_cfg.module_for_function(cfn.name) or "unassigned"
        out_dir = out_base / module
        out_dir.mkdir(parents=True, exist_ok=True)

        fn = extract_function(source, cfn.name)
        contract = attach_contract(source, cfn.name)
        if not contract.postconditions and not contract.preconditions:
            from litespec.extraction.contract_attachment import synthesize_contract

            contract = synthesize_contract(fn.return_type, cfn.name)
        params = [(n, c_param_to_type_expr(t, n)) for n, t in fn.parameters]
        from litespec.lowering.effect_expr_to_rust import set_var_struct_types

        set_var_struct_types(
            {n: t for n, t in params + fn.state_vars if t not in ("Nat", "Int", "Bool", "Rat", "Unit", "String")}
        )
        isir = emit_isir_module(cfn.name, fn.state_vars, fn.effect, contract, params=params)
        check = validate_isir(isir)
        if not check.ok:
            print(f"{cfn.name}: invalid ISIR: {check.errors}", file=sys.stderr)
            return 1
        target_file = out_dir / f"{cfn.name}.isir"
        target_file.write_text(dumps_isir(isir), encoding="utf-8")
        if args.dump_lir:
            from litespec.lir.lir_dump import write_lir_dump

            write_lir_dump(
                out_dir / f"{cfn.name}.lir",
                fn,
                word_bits=tm_default.word_bits,
                type_model="default",
                source_file=args.file,
                source_commit=target_cfg.source_commit,
                target=target_cfg.name,
            )
        print(f"emitted {target_file}")
    if args.dump_lir:
        from litespec.lir.lir_dump import update_lir_manifest

        manifest = update_lir_manifest(out_base)
        print(f"updated {manifest}")
    return 0
