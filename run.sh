#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

export UV_CACHE_DIR="${UV_CACHE_DIR:-$ROOT/../.uv-cache}"

UV_BIN=""
if command -v uv >/dev/null 2>&1; then
  UV_BIN="uv"
else
  for c in "$HOME/miniconda3/bin/uv" "$HOME/miniconda/bin/uv" "$HOME/.cargo/bin/uv" "$HOME/.local/bin/uv" "/usr/local/bin/uv"; do
    if [ -x "$c" ]; then UV_BIN="$c"; break; fi
  done
fi
if [ -z "$UV_BIN" ]; then
  echo "run.sh: 'uv' not found; install it (https://docs.astral.sh/uv/) or add it to PATH" >&2
  exit 2
fi
UV="$UV_BIN run"

usage() {
  cat <<'EOF'
Usage: ./run.sh <command> [options]

Pipeline commands:
  validate, extract, lower, lower-to-rust, decompose, emit-isir, verify
  verify-ec, verify-isir, verify-contracts, lift, check, schema, conformance
  coverage, generate-tests, generate-combined, pipeline
  isir-completeness, ec-completeness, build-gn, repo-init
  requirements-lir
  fetch-source, test, format, shell

Target commands (delegate to targets/<port>/run.sh):
  build, qemu, asm
  riscv-qemu     build + boot the RISC-V QEMU virt image (targets/rliteos/run-riscv.sh)
  x86-qemu       build + boot the x86 Multiboot image (targets/rliteos/run-x86.sh)
  aarch64-qemu   build + boot the AArch64 QEMU virt image (targets/rliteos/run-aarch64.sh)

Workspace:
  clean          caches + artifacts + third_party/ (keeps .venv + uv caches)
  clean --all    also removes .venv + uv caches (full reset)
EOF
}

CMD="${1:-}"
shift 2>/dev/null || true

run_full_tests() {
  source scripts/dev-env.sh
  for m in kernel_mm bitmap list mux event queue sem sys task sched swtmr arch_mmu pm; do
    $UV python scripts/generate_combined_sources.py "$m" --out /tmp >/dev/null
  done
  for n in 2 3 4 5; do cp /tmp/los_task_combined.c /tmp/los_task${n}_combined.c; done
  for n in 2 3 4; do cp /tmp/los_sched_combined.c /tmp/los_sched${n}_combined.c; done
  cp /tmp/los_swtmr_combined.c /tmp/los_swtmr2_combined.c
  $UV pytest -p no:cacheprovider "$@"
}

case "$CMD" in
  validate)       $UV python -m litespec validate "$@" ;;
  extract)        $UV python -m litespec extract "$@" ;;
  lower)          $UV python -m litespec lower "$@" ;;
  lower-to-rust)  $UV python -m litespec lower-to-rust "$@" ;;
  decompose)      $UV python -m litespec decompose "$@" ;;
  emit-isir)      $UV python -m litespec emit-isir "$@" ;;
  fetch-source)   $UV python -m litespec fetch-source "$@" ;;
  verify)         $UV python -m litespec verify "$@" ;;
  verify-ec)      $UV python -m litespec verify-ec "$@" ;;
  verify-isir)    $UV python -m litespec verify-isir "$@" ;;
  verify-contracts) $UV python -m litespec verify-contracts "$@" ;;
  lift)           $UV python -m litespec lift "$@" ;;
  check)          $UV python -m litespec check "$@" ;;
  schema)         $UV python -m litespec schema "$@" ;;
  conformance)    $UV python -m litespec conformance "$@" ;;
  coverage)       $UV python -m litespec coverage "$@" ;;
  generate-tests) $UV python -m litespec generate-tests "$@" ;;
  generate-combined) $UV python scripts/generate_combined_sources.py "$@" ;;
  isir-completeness) $UV python -m litespec isir-completeness "$@" ;;
  ec-completeness)   $UV python -m litespec ec-completeness "$@" ;;
  requirements-lir)  $UV python -m litespec requirements-lir "$@" ;;
  test)           run_full_tests "$@" ;;
  format)         $UV ruff format src tests && $UV ruff check src tests ;;
  build-gn)       $UV python -m litespec build-gn "$@" ;;
  repo-init)      $UV python -m litespec repo-init "$@" ;;
  pipeline)       $UV python -m litespec pipeline "$@" ;;
  shell)          $UV bash "$@" ;;
  clean|--clean)
    rm -rf .pytest_cache .ruff_cache .mypy_cache .coverage htmlcov
    rm -rf librust_out.rlib kernel_mm
    rm -rf output tmp* temp* dist .eggs
    find . -maxdepth 2 -name "*.egg-info" -type d -exec rm -rf {} + 2>/dev/null || true
    entry="$(PYTHONDONTWRITEBYTECODE=1 $UV python -c "from litespec.targets import target_entrypoint; p=target_entrypoint(); print(p if p else '')")"
    if [ -n "$entry" ] && [ -x "$entry" ]; then
      "$entry" clean
    fi
    rm -rf third_party .repo-home
    if [ "${1:-}" = "--all" ]; then
      rm -rf .venv .python-version
      rm -rf .tools
      echo "cleaned workspace (--all): caches, artifacts, third_party/, .venv, .tools"
      echo "  recreate the toolchain with: ./install.sh --toolchain"
    else
      echo "cleaned workspace: caches, artifacts, third_party/ (kept .venv/.tools; use --all to drop them)"
    fi
    find . -type d -name __pycache__ -prune -exec rm -rf {} + 2>/dev/null || true
    ;;
  riscv-qemu)
    RISCV_SCRIPT="targets/rliteos/run-riscv.sh"
    if [ ! -x "$RISCV_SCRIPT" ]; then
      echo "run.sh: $RISCV_SCRIPT not found" >&2
      exit 2
    fi
    "$RISCV_SCRIPT"
    exec qemu-system-riscv64 -machine virt -nographic \
      -kernel targets/rliteos/build/rliteos-riscv.elf
    ;;
  x86-qemu)
    X86_SCRIPT="targets/rliteos/run-x86.sh"
    if [ ! -x "$X86_SCRIPT" ]; then
      echo "run.sh: $X86_SCRIPT not found" >&2
      exit 2
    fi
    "$X86_SCRIPT"
    exec qemu-system-x86_64 -nographic -kernel targets/rliteos/build/rliteos-x86.elf
    ;;
  aarch64-qemu)
    A64_SCRIPT="targets/rliteos/run-aarch64.sh"
    if [ ! -x "$A64_SCRIPT" ]; then
      echo "run.sh: $A64_SCRIPT not found" >&2
      exit 2
    fi
    "$A64_SCRIPT"
    exec qemu-system-aarch64 -machine virt -cpu cortex-a53 -m 128M -nographic \
      -kernel targets/rliteos/build/rliteos-aarch64.elf
    ;;
  build|qemu|asm)
    entry="$($UV python -c "from litespec.targets import target_entrypoint; p=target_entrypoint(); print(p if p else '')")"
    if [ -z "$entry" ] || [ ! -x "$entry" ]; then
      echo "run.sh: no target entry point configured (targets/<port>/run.sh)" >&2
      exit 2
    fi
    exec "$entry" "${CMD#--}"
    ;;
  ""|-h|--help|help) usage ;;
  *) echo "run.sh: unknown command: $CMD" >&2; echo; usage; exit 2 ;;
esac
