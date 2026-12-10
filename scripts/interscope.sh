#!/usr/bin/env bash
# scripts/interscope.sh — install the InterScope dependency (clone → pin → deps → verify).
#
# Pipeline:
#   1. Clone InterScope (INTERSCOPE_REPO / config/interscope/interscope.yaml) into
#      third_party/interscope when absent, and check out the pinned commit when it exists.
#   2. Verify the entry point (run.sh), the ISIR schema, and the Python package layout.
#   3. Verify the clone and install its Python environment.
#   4. Install InterScope's Python environment (uv venv + its Python deps). REQUIRED.
#   5. Best-effort: install the proof toolchains (opam/Kōika switch, ACL2, rocq-mcp)
#      via InterScope's own installer — skipped with --skip-toolchains.
#   6. Configure the LLM provider when requested (--configure-llm[=<provider>]).
#   7. Smoke-verify the installation: run `isir verify --dry-run` on InterScope's own
#      example (parse + JSON-schema validation, no toolchains needed). This is a hard
#      check — an install that cannot parse its own example is a failed install.
#
# Flags:
#   --configure-llm          auto-detect an available LLM API key and set the
#                            provider in conf/config.yaml (api_key uses ${VAR})
#   --configure-llm=<p>      force a provider: deepseek | openai | anthropic
#   --skip-toolchains        skip opam/Kōika/ACL2/rocq-mcp (Python-only install;
#                            `verify --dry-run` and LiteSpec's client still work;
#                            re-run --interscope later to resume the toolchains)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IS_ROOT="${ROOT}/third_party/interscope"

# opam switch InterScope's Kōika backend expects (mirrors its install.sh default).
KOIKA_SWITCH_NAME="${KOIKA_SWITCH_NAME:-coq-8.18-ocaml-4.14}"

# The InterScope official repo is configurable in config/interscope/interscope.yaml
# (``interscope.repo``); INTERSCOPE_REPO overrides it (e.g. a mirror). The default
# fallback is the official GitHub site.
read_repo() {
    python3 - "${ROOT}/config/interscope/interscope.yaml" <<'PY' 2>/dev/null
import sys
try:
    import yaml
    data = yaml.safe_load(open(sys.argv[1], encoding="utf-8")) or {}
    print((data.get("interscope") or {}).get("repo", ""))
except Exception:
    print("")
PY
}
IS_REPO="${INTERSCOPE_REPO:-$(read_repo)}"
IS_REPO="${IS_REPO:-https://github.com/ywci/interscope}"

CONFIGURE_LLM=0
LLM_PROVIDER=""
SKIP_TOOLCHAINS=0
for arg in "$@"; do
    case "$arg" in
        --configure-llm) CONFIGURE_LLM=1 ;;
        --configure-llm=*) CONFIGURE_LLM=1; LLM_PROVIDER="${arg#--configure-llm=}" ;;
        --skip-toolchains) SKIP_TOOLCHAINS=1 ;;
        *) echo "interscope.sh: unknown flag: $arg" >&2; exit 2 ;;
    esac
done

# ---- proof-toolchain leg (run by the full install; --skip-toolchains opts out) ----

# backend availability probes (non-zero exit when present)
have() { command -v "$1" >/dev/null 2>&1; }

toolchain_present() {
    # All three proof backends usable → the toolchain leg can be skipped.
    have acl2 && have sby && have verilator && [ -x "${IS_ROOT}/tools/koika/cuttlec.exe" ] 2>/dev/null
}

toolchain_status() {
    echo "interscope: toolchain status"
    local koika_switch=0
    if have opam && opam switch list --short 2>/dev/null | grep -q "^${KOIKA_SWITCH_NAME}$"; then
        koika_switch=1
    fi
    local pkg_hint="apt (Linux): sudo apt-get install"
    if command -v brew >/dev/null 2>&1; then pkg_hint="brew (macOS): brew install"; fi
    if have acl2; then echo "  [ok]   acl2 — theorem prover (ACL2 backend)"; else echo "  [MISS] acl2 — theorem prover (ACL2 backend)          — $pkg_hint acl2"; fi
    if [ "$koika_switch" = 1 ]; then echo "  [ok]   opam switch ${KOIKA_SWITCH_NAME} (Kōika/Coq backend)"; else echo "  [MISS] opam switch ${KOIKA_SWITCH_NAME} (Kōika/Coq backend) — install opam, then: opam switch create ${KOIKA_SWITCH_NAME} ocaml-base-compiler.4.14.2 --yes && opam install coq=8.18.0 -y"; fi
    if [ -x "${IS_ROOT}/tools/koika/cuttlec.exe" ]; then echo "  [ok]   cuttlec — Kōika compiler"; else echo "  [MISS] cuttlec — Kōika compiler (tools/koika)          — built by InterScope's installer once the switch exists"; fi
    if have sby && have verilator; then echo "  [ok]   SymbiYosys + Verilator (model_checking backend)"; else echo "  [MISS] SymbiYosys + Verilator (model_checking backend) — $pkg_hint yosys symbiyosys z3 verilator"; fi
    if [ -d "${IS_ROOT}/tools/rocq-mcp" ]; then echo "  [ok]   rocq-mcp (Coq/Rocq MCP integration)"; else echo "  [MISS] rocq-mcp (tools/rocq-mcp)                      — cloned by InterScope's installer (git + pip -e)"; fi
    local missing=0
    have acl2 || missing=1
    [ "$koika_switch" = 1 ] || missing=1
    have sby || missing=1
    have verilator || missing=1
    [ "$missing" = 1 ] && echo "interscope: some proof backends unavailable — re-run ./install.sh --interscope to (re)install them"
    return "$missing"
}

run_toolchain_leg() {
    # Leverage InterScope's own installer for the proof toolchains. Caveats:
    #  * it is all-or-nothing: its Python-deps step and its opam step hard-exit
    #    on failure, so later tools (Kōika/SymbiYosys) are skipped when opam
    #    fails — the status report below shows exactly what came out of it;
    #  * no per-tool flags exist, so partial installs must be resumed manually.
    if toolchain_present; then
        echo "interscope: proof toolchains already installed (acl2 + sby/verilator + cuttlec) — skipping the installer"
        toolchain_status
        return 0
    fi
    # Pre-flight: what the installer will attempt, and which host facilities exist.
    echo "interscope: toolchain requirements — InterScope's installer will attempt:"
    echo "  acl2 + acl2-mcp  (package manager: apt/brew, then git + pip)"
    echo "  rocq-mcp         (git clone + pip install -e)"
    echo "  opam → opam switch ${KOIKA_SWITCH_NAME} (OCaml 4.14.2 + Coq 8.18) → Kōika build (cuttlec)"
    echo "  SymbiYosys       (yosys + sby + z3 + verilator via apt/brew)"
    echo "interscope: host facilities — apt: $(have apt-get && echo yes || echo no), brew: $(have brew && echo yes || echo no), opam: $(have opam && echo yes || echo no), git: $(have git && echo yes || echo no)"
    # opam must not write to the host home (read-only outside the workspace in
    # sandboxed environments) — keep the opam root workspace-local.
    export OPAMROOT="${OPAMROOT:-$ROOT/../.opam}"
    echo "interscope: OPAMROOT=$OPAMROOT (workspace-local)"
    echo "interscope: installing proof toolchains via InterScope's installer (opam + Kōika switch + ACL2 + SymbiYosys)..."
    mkdir -p "${IS_ROOT}/build"
    local log="${IS_ROOT}/build/install-toolchains.log"
    if ! bash "${IS_ROOT}/install.sh" --install-koika-switch >"$log" 2>&1; then
        echo "interscope: WARNING — toolchain install failed; last lines of $log:" >&2
        tail -n 15 "$log" >&2 || true
        echo "interscope: 'verify --dry-run' and LiteSpec's client remain usable; see the status below" >&2
    fi
    toolchain_status || true
}

# 1. Clone when absent (never clobber a manual copy).
if [ ! -d "${IS_ROOT}" ]; then
    echo "interscope: cloning ${IS_REPO}"
    git clone "${IS_REPO}" "${IS_ROOT}"
fi


# 2. Structural verification of the clone.
if [ ! -x "${IS_ROOT}/run.sh" ]; then
    echo "interscope: entry point ${IS_ROOT}/run.sh not found" >&2
    exit 1
fi
if [ ! -f "${IS_ROOT}/conf/schemas/isir_schema.yaml" ]; then
    echo "interscope: schema ${IS_ROOT}/conf/schemas/isir_schema.yaml not found" >&2
    exit 1
fi
if [ ! -f "${IS_ROOT}/src/isir/parser/parser.py" ]; then
    echo "interscope: Python package ${IS_ROOT}/src/isir not found" >&2
    exit 1
fi

# 3. Report the clone (the default branch HEAD is authoritative; no pin).
SHA="$(git -C "${IS_ROOT}" rev-parse HEAD 2>/dev/null || echo "unknown")"
echo "interscope: clone at ${SHA} from ${IS_REPO}"

# 4. Python environment (REQUIRED). Uses uv; falls back to python3 -m venv + pip.
# Resilient to a down package index: skips the install when the deps are already
# importable, retries offline from the uv cache, and degrades only when the
# missing pieces are the optional LLM runtime (openai/httpx) rather than the core.
install_python_env() {
    local venv="${IS_ROOT}/.venv"
    # httpx is openai's runtime dependency (InterScope's installer omits it);
    # without it the ACL2 proof skill fails to initialize even with --no-llm.
    # mcp/pydantic are pinned to the pair the bundled acl2-mcp server needs
    # (mcp 2.x removed the Server decorators; pydantic 2.14 removed
    # eval_type_backport that mcp 1.20 imports).
    local required=("jsonschema>=4.0" "click>=8.0" "pytest>=7.0" "mcp==1.20.0" "pydantic==2.13.3" "pyyaml>=6.0" "httpx==0.27.2" "openai==1.109.1" "anthropic==1.17.0")
    local optional=("openai>=1.0" "anthropic>=0.30" "requests>=2.28")
    local core_imports="jsonschema, click, mcp, yaml"
    local all_imports="jsonschema, click, mcp, yaml, openai, httpx, requests"

    UV_BIN=""
    if command -v uv >/dev/null 2>&1; then
        UV_BIN="uv"
    else
        for c in "$HOME/miniconda3/bin/uv" "$HOME/miniconda/bin/uv" "$HOME/.cargo/bin/uv" "$HOME/.local/bin/uv" "/usr/local/bin/uv"; do
            if [ -x "$c" ]; then UV_BIN="$c"; break; fi
        done
    fi

    if [ -n "$UV_BIN" ]; then
        # Host ~/.cache may be read-only; keep the uv cache workspace-local.
        export UV_CACHE_DIR="${UV_CACHE_DIR:-$ROOT/../.uv-cache}"
        export UV_PYTHON_INSTALL_DIR="${UV_PYTHON_INSTALL_DIR:-$ROOT/../.uv-python}"
        if [ ! -x "$venv/bin/python" ]; then
            "$UV_BIN" venv --python 3.12 --seed "$venv"
        fi
    else
        echo "interscope: uv not found — falling back to python3 -m venv" >&2
        if [ ! -x "$venv/bin/python" ]; then
            python3 -m venv "$venv"
        fi
    fi
    if [ ! -x "$venv/bin/python" ]; then
        echo "interscope: Python environment creation failed ($venv)" >&2
        exit 1
    fi

    if VIRTUAL_ENV="$venv" "$venv/bin/python" -c "import $all_imports" 2>/dev/null; then
        echo "interscope: Python dependencies already present — skipping pip install"
        return 0
    fi

    local pip_cmd=()
    if [ -n "$UV_BIN" ]; then
        pip_cmd=("$UV_BIN" "pip")
    else
        pip_cmd=("$venv/bin/pip")
    fi

    if VIRTUAL_ENV="$venv" "${pip_cmd[@]}" install "${required[@]}" "${optional[@]}" 2>/dev/null; then
        echo "interscope: Python dependencies installed"
        return 0
    fi
    # Offline fallback: the workspace uv cache may hold the wheels.
    if [ -n "$UV_BIN" ] && VIRTUAL_ENV="$venv" "$UV_BIN" pip install --offline "${required[@]}" "${optional[@]}" 2>/dev/null; then
        echo "interscope: Python dependencies installed from the local uv cache"
        return 0
    fi
    # Degrade only when the CORE packages are usable; the LLM runtime
    # (openai/httpx) is optional for dry-run/parser/client and reports its own
    # clear error when the proof skill needs it.
    if VIRTUAL_ENV="$venv" "$venv/bin/python" -c "import $core_imports" 2>/dev/null; then
        echo "interscope: WARNING — pip install failed (package index unreachable?); core packages present, but the LLM runtime (openai/httpx) may be missing — proof automation will fail until it is installed" >&2
        return 0
    fi
    echo "interscope: Python dependency install failed (core packages missing)" >&2
    exit 1
}

install_python_env

# 5. Proof toolchains (BEST-EFFORT; not needed for dry-run/parser/client).
# Leverages InterScope's own installer (opam/Kōika switch, ACL2, rocq-mcp,
# SymbiYosys); output goes to build/install-toolchains.log and a status matrix
# is reported afterwards. A failing opam must not undo the recorded pin.
if [ "$SKIP_TOOLCHAINS" = 1 ]; then
    echo "interscope: --skip-toolchains — opam/Kōika/ACL2 NOT installed; theorem-proving backends will be unavailable"
    echo "interscope: re-run ./install.sh --interscope (without --skip-toolchains) to install them later"
    toolchain_status || true
else
    run_toolchain_leg
fi

detect_llm() {
    # Preferred default is DeepSeek when DEEPSEEK_API_KEY is non-empty;
    # OpenAI and Anthropic are fallbacks. All checks require a non-empty value.
    if [ -n "${DEEPSEEK_API_KEY:-}" ]; then echo "deepseek"
    elif [ -n "${OPENAI_API_KEY:-}" ]; then echo "openai"
    elif [ -n "${ANTHROPIC_API_KEY:-}" ]; then echo "anthropic"
    else echo ""; fi
}

ollama_available() {
    # ollama serves the OpenAI-compatible API on localhost:11434 by default.
    command -v curl >/dev/null 2>&1 && \
        curl -fsS --max-time 2 http://localhost:11434/api/tags >/dev/null 2>&1
}

configure_llm() {
    local cfg="${IS_ROOT}/conf/config.yaml"
    [ -f "$cfg" ] || { echo "interscope: no conf/config.yaml to configure" >&2; return 0; }
    local provider="${LLM_PROVIDER:-$(detect_llm)}"
    if [ -z "$provider" ]; then
        if ollama_available; then
            echo "interscope: no LLM API key detected; local ollama server is reachable — keeping llm.provider=ollama"
        else
            echo "interscope: no LLM API key (DEEPSEEK_API_KEY/OPENAI_API_KEY/ANTHROPIC_API_KEY) and no local ollama server — llm.provider left as-is; proof automation will fail until a provider is configured" >&2
        fi
        return 0
    fi
    python3 - "$cfg" "$provider" <<'PY'
import re, sys

cfg_path, provider = sys.argv[1], sys.argv[2].lower()
PRESETS = {
    "deepseek":  ("deepseek", "deepseek-chat", "DEEPSEEK_API_KEY", "https://api.deepseek.com/v1"),
    "openai":    ("openai", "gpt-4o-mini", "OPENAI_API_KEY", "https://api.openai.com/v1"),
    "anthropic": ("anthropic", "claude-sonnet-4-5", "ANTHROPIC_API_KEY", None),
}
if provider not in PRESETS:
    print(f"interscope: unsupported LLM provider {provider!r} (deepseek|openai|anthropic)", file=sys.stderr)
    sys.exit(2)

name, model, key_env, base_url = PRESETS[provider]
text = open(cfg_path, encoding="utf-8").read()

def set_key(key, value):
    # replace the first occurrence (the top-level llm: block's key)
    return re.sub(r'(?m)^(\s*' + key + r':\s*)"[^"]*"',
                  lambda m: m.group(1) + '"' + value + '"', text, count=1)

text = set_key("provider", name)
text = set_key("model", model)
text = set_key("api_key", "${" + key_env + "}")
endpoint = base_url if base_url else "(SDK default endpoint)"
if base_url:
    text = set_key("base_url", base_url)

open(cfg_path, "w", encoding="utf-8").write(text)
print(f"interscope: LLM provider updated → provider={name}, model={model}, api_key=${{{key_env}}}, base_url={endpoint}")
PY
}

# 6. LLM configuration.
if [ "$CONFIGURE_LLM" = 1 ]; then
    configure_llm
else
    # best-effort hint without mutating the clone
    local_provider="$(detect_llm)"
    if [ -n "$local_provider" ]; then
        echo "interscope: ${local_provider}_API_KEY detected — run with --configure-llm to switch conf/config.yaml"
    elif ollama_available; then
        echo "interscope: no LLM API key detected; local ollama server is reachable — default llm.provider=ollama"
    else
        echo "interscope: no LLM API key and no local ollama server — set DEEPSEEK_API_KEY/OPENAI_API_KEY/ANTHROPIC_API_KEY (or run a local ollama) to enable proof automation"
    fi
fi

# 7. Smoke verification: the installed tool must parse and schema-validate its own
# example through its own venv. Hard check — this is what "installed" means.
SMOKE_ISIR="${IS_ROOT}/examples/acc/acc.isir"
if [ ! -f "$SMOKE_ISIR" ]; then
    SMOKE_ISIR="$(find "${IS_ROOT}/examples" -name '*.isir' | head -n 1 || true)"
fi
if [ -z "$SMOKE_ISIR" ] || [ ! -f "$SMOKE_ISIR" ]; then
    echo "interscope: no example .isir found for the install smoke check" >&2
    exit 1
fi
echo "interscope: smoke-verifying the install (dry-run verify on ${SMOKE_ISIR#"${IS_ROOT}/"})"
# InterScope resolves its project root (conf/config.yaml) from the working
# directory, so the smoke check must run inside the clone.
if ! (cd "${IS_ROOT}" && PYTHONPATH="${IS_ROOT}/src" ".venv/bin/python" -m isir.cli.verify "$SMOKE_ISIR" --dry-run >/dev/null 2>&1); then
    echo "interscope: install FAILED — 'isir verify --dry-run' failed on its own example" >&2
    exit 1
fi
echo "interscope: install verified — InterScope ${SHA:0:7} is operational (parser + schema validation)"
