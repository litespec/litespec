#!/usr/bin/env bash
# install.sh — the sole installation entry point for LiteSpec.
#
# Idempotent. Creates a uv-managed Python environment and installs the InterScope
# dependency (clone → verify → its own deps) by default.
#
# The sandbox-portable C/Rust/QEMU toolchain (clang/lld, armv7a-none-eabi and
# riscv64gc-unknown-none-elf Rust targets, gn, qemu-system-{arm,riscv64}) lives
# under .tools/ and is activated by scripts/dev-env.sh. Because the host
# filesystem is read-only outside the workspace, these are workspace-local
# .deb-extracted equivalents, not apt installs; `--toolchain` verifies them.
# ACL2 (the strict prover gate) is provisioned separately via Homebrew.
#
# Flags:
#   (none)             Python environment + InterScope (default)
#   --python-only      Python environment only
#   --interscope       InterScope: clone → Python deps → proof toolchains
#                      (unless --skip-toolchains) → smoke verify. Idempotent —
#                      re-run it to resume a partial install.
#   --skip-toolchains  with --interscope: skip the opam/Kōika/ACL2 toolchains
#   --toolchain        Portable toolchain: verify .tools/ + .rustsysroot and
#                      install them when components are missing (informational
#                      on hosts where the .deb toolchain cannot be built)
#   --configure-llm=<p>  force an LLM provider: deepseek | openai | anthropic
#   --no-configure-llm   skip the automatic LLM auto-detection (default: on)
#   --rust-only        Rust toolchain + verification tools (best-effort, informational)
#   --backends-only    Verify ISIR backends (best-effort, informational)
#   --clean            Remove the virtualenv and reinstall
#
# LLM configuration is automatic by default: InterScope's conf/config.yaml is
# rewritten to use the first detected API key (DEEPSEEK_API_KEY, then OPENAI_API_KEY,
# then ANTHROPIC_API_KEY) with the key referenced via ${VAR} (never baked in). Use
# --no-configure-llm to keep the clone's default (ollama).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

MODE="all"
CLEAN=0
CONFIGURE_LLM=1
LLM_PROVIDER=""
SKIP_TOOLCHAINS=0
PY_VERSION="${PY_VERSION:-3.12}"
for arg in "$@"; do
  case "$arg" in
    --python-only) MODE="python" ;;
    --rust-only) MODE="rust" ;;
    --interscope) MODE="interscope" ;;
    --backends-only) MODE="backends" ;;
    --toolchain) MODE="toolchain" ;;
    --clean) CLEAN=1 ;;
    --configure-llm) CONFIGURE_LLM=1 ;;
    --configure-llm=*) CONFIGURE_LLM=1; LLM_PROVIDER="${arg#--configure-llm=}" ;;
    --no-configure-llm) CONFIGURE_LLM=0 ;;
    --skip-toolchains) SKIP_TOOLCHAINS=1 ;;
    *) echo "install.sh: unknown flag: $arg" >&2; exit 2 ;;
  esac
done

IS_FLAGS=""
if [ "$CONFIGURE_LLM" = 1 ]; then
  IS_FLAGS="--configure-llm${LLM_PROVIDER:+=${LLM_PROVIDER}}"
fi
if [ "$SKIP_TOOLCHAINS" = 1 ]; then
  IS_FLAGS="$IS_FLAGS --skip-toolchains"
fi

log() { printf '\033[1;32m[install]\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m[install]\033[0m %s\n' "$*" >&2; }

if ! command -v uv >/dev/null 2>&1; then
  for c in "$HOME/miniconda3/bin" "$HOME/miniconda/bin" "$HOME/.cargo/bin" "$HOME/.local/bin"; do
    if [ -x "$c/uv" ]; then export PATH="$c:$PATH"; break; fi
  done
fi
command -v uv >/dev/null 2>&1 || {
  echo "install.sh: 'uv' is required but not found on PATH." >&2
  echo "Install it from https://docs.astral.sh/uv/getting-started/installation/" >&2
  exit 1
}

if [ "$CLEAN" = "1" ]; then
  log "removing .venv"
  rm -rf "$ROOT/.venv"
fi

case "$MODE" in
  all)
    log "creating uv environment (python ${PY_VERSION})"
    uv sync --extra dev --python "${PY_VERSION}"
    log "python environment ready: ${ROOT}/.venv"
    log "installing InterScope (clone → verify → deps)"
    bash "$ROOT/scripts/interscope.sh" $IS_FLAGS || warn "InterScope install failed; run ./install.sh --interscope to retry"
    ;;
  python)
    log "creating uv environment (python ${PY_VERSION})"
    uv sync --extra dev --python "${PY_VERSION}"
    log "python environment ready: ${ROOT}/.venv"
    ;;
  rust)
    warn "Rust toolchain + verification tools (kani, verus, smack, rem, creusot) install is deferred (informational)."
    ;;
  toolchain)
    missing=0
    for p in .tools/bin/clang .tools/bin/ld.lld .tools/qemu-root/usr/bin/qemu-system-arm; do
      if [ ! -x "$p" ] && [ ! -f "$p" ]; then missing=1; break; fi
    done
    if [ "$missing" = 1 ] || [ ! -d "$ROOT/../.rustsysroot/lib/rustlib/armv7a-none-eabi" ]; then
      log "portable toolchain incomplete — installing (.tools/ + .rustsysroot)"
      bash "$ROOT/scripts/toolchain.sh" || warn "portable toolchain install failed (see messages above)"
    fi
    if command -v rustup >/dev/null 2>&1 && ! rustup target list --installed 2>/dev/null | grep -q riscv64gc-unknown-none-elf; then
      log "installing the riscv64gc-unknown-none-elf rust-std (the RISC-V boot)"
      rustup target add riscv64gc-unknown-none-elf || warn "riscv64 target add failed"
    fi
    log "verifying portable toolchain:"
    for p in .tools/bin/clang .tools/bin/ld.lld .tools/qemu-root/usr/bin/qemu-system-arm .tools/bin/gn; do
      if [ -x "$p" ] || [ -f "$p" ]; then
        log "  ok: $p"
      else
        warn "  missing: $p"
      fi
    done
    if [ -d "$ROOT/../.rustsysroot/lib/rustlib/armv7a-none-eabi" ]; then
      log "  ok: armv7a-none-eabi rust-std ($ROOT/../.rustsysroot)"
    else
      warn "  missing: armv7a-none-eabi rust-std ($ROOT/../.rustsysroot)"
    fi
    if command -v qemu-system-riscv64 >/dev/null 2>&1 || [ -f .tools/qemu-root/usr/bin/qemu-system-riscv64 ]; then
      log "  ok: qemu-system-riscv64 (the RISC-V boot)"
    else
      warn "  missing: qemu-system-riscv64 (the RISC-V boot gate skips without it)"
    fi
    if command -v acl2 >/dev/null 2>&1; then
      log "  ok: acl2 (the strict prover gate; Homebrew)"
    else
      warn "  missing: acl2 — install via Homebrew for the strict prover gate"
    fi
    log "activate with: source scripts/dev-env.sh"
    warn "components are workspace-local .deb-extracted equivalents (host /usr is read-only)"
    ;;
  interscope)
    bash "$ROOT/scripts/interscope.sh" $IS_FLAGS
    ;;
  backends)
    warn "ISIR backends (koika, acl2, symbiyosys, verilator, coq, rocq) are informational."
    ;;
esac

log "done"
