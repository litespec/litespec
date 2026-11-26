# tests/unit/test_install_script.py
#
# Tests for the rliteos install script's Rust-target download logic.

import subprocess

from litespec.targets import integration_path, load_target


def _script() -> str:
    return integration_path(load_target("liteos"), "targets/rliteos/install.sh").read_text(encoding="utf-8")


def _dist_ver(ver: str) -> str:
    """Run the install script's version→dist-name mapping for a rustc version."""
    script = f'''
        ver="{ver}"
        dist_ver="$ver"
        case "$ver" in
            *nightly*) dist_ver="nightly" ;;
        esac
        echo "$dist_ver"
    '''
    return subprocess.run(["bash", "-c", script], capture_output=True, text=True).stdout.strip()


def test_dist_version_mapping():
    # the dist archive uses "nightly" for the nightly channel (not "1.95.0-nightly")
    assert _dist_ver("1.95.0-nightly") == "nightly"
    # stable and beta keep their full version number
    assert _dist_ver("1.92.0") == "1.92.0"
    assert _dist_ver("1.94.0-beta.1") == "1.94.0-beta.1"


def test_install_script_handles_nightly_and_mirrors():
    text = _script()
    assert "rsproxy.cn" in text
    assert "static.rust-lang.org" in text
    assert '*nightly*) dist_ver="nightly"' in text
    assert "multirust-channel-manifest.toml" in text
    assert "rust-std-$dist_ver-$RUST_TARGET.tar.xz" in text


def test_install_script_syntax():
    subprocess.run(["bash", "-n", integration_path(load_target("liteos"), "targets/rliteos/install.sh")], check=True)


def test_install_script_no_undefined_dist_server():
    # the removed shell variable must not leak as a reference (the env var
    # RUSTUP_DIST_SERVER is legitimate and still present)
    text = _script()
    assert "$DIST_SERVER" not in text
    assert "RUSTUP_DIST_SERVER=https://rsproxy.cn" in text


def test_interscope_install_clones_if_missing():
    from pathlib import Path

    repo = Path(__file__).resolve().parents[2]
    text = (repo / "scripts" / "interscope.sh").read_text(encoding="utf-8")
    assert "git clone" in text
    assert "INTERSCOPE_REPO" in text
    assert "https://github.com/ywci/interscope" in text
    # clone only when the directory is absent (never clobber a manual copy)
    assert 'if [ ! -d "${IS_ROOT}" ]' in text
    # reports the clone, then installs InterScope's own dependencies
    assert "interscope.yaml" in text
    assert 'bash "${IS_ROOT}/install.sh"' in text
    # deps install is best-effort
    assert "WARNING" in text
    # the Python environment is REQUIRED and installed before the toolchains
    assert "install_python_env" in text
    assert "jsonschema>=4.0" in text
    # post-install smoke verification is a hard check
    assert "smoke-verifying the install" in text
    assert "install verified" in text
    assert "isir.cli.verify" in text
    # the smoke check runs inside the clone (InterScope resolves conf/ from cwd)
    assert 'cd "${IS_ROOT}"' in text
    subprocess.run(["bash", "-n", str(repo / "scripts" / "interscope.sh")], check=True)


def test_interscope_install_supports_skip_toolchains_resume():
    from pathlib import Path

    repo = Path(__file__).resolve().parents[2]
    text = (repo / "scripts" / "interscope.sh").read_text(encoding="utf-8")
    assert "--skip-toolchains" in text
    assert "SKIP_TOOLCHAINS" in text
    # toolchains are best-effort; the Python env + smoke check are not
    assert "theorem-proving backends will be unavailable" in text
    # resume = re-run the single --interscope flag (no split toolchains mode)
    assert "re-run ./install.sh --interscope" in text
    assert "--toolchains-only" not in text


def test_interscope_install_uses_the_default_branch_without_a_pin():
    from pathlib import Path

    repo = Path(__file__).resolve().parents[2]
    text = (repo / "scripts" / "interscope.sh").read_text(encoding="utf-8")
    # no pin is recorded anymore: the clone's default-branch HEAD is authoritative
    assert "checking out pinned commit" not in text
    assert "commit:" not in text
    assert "interscope: clone at" in text


def test_interscope_install_leverages_toolchain_installer():
    from pathlib import Path

    repo = Path(__file__).resolve().parents[2]
    text = (repo / "scripts" / "interscope.sh").read_text(encoding="utf-8")
    # the proof toolchains are installed by InterScope's OWN installer
    assert 'bash "${IS_ROOT}/install.sh" --install-koika-switch' in text
    # its output is captured to a log so the failure point is visible
    assert "install-toolchains.log" in text
    # the toolchain leg is skipped when every backend is already present
    assert "already installed" in text and "cuttlec.exe" in text
    # a pre-flight reports what will be attempted and which host facilities exist
    assert "toolchain requirements" in text
    assert "host facilities" in text
    # opam is kept workspace-local (host home may be read-only)
    assert "OPAMROOT" in text
    # a per-backend status matrix with remediation is reported afterwards
    assert "toolchain_status()" in text
    assert "acl2 — theorem prover" in text
    assert "SymbiYosys + Verilator" in text
    assert "rocq-mcp" in text
    assert "opam switch create" in text


def test_root_install_includes_interscope_by_default():
    from pathlib import Path

    repo = Path(__file__).resolve().parents[2]
    text = (repo / "install.sh").read_text(encoding="utf-8")
    assert 'MODE="all"' in text
    assert "scripts/interscope.sh" in text
    # opt-out flags still available
    assert "--python-only" in text
    assert "--interscope" in text
    # --configure-llm forwards the LLM provider flag to scripts/interscope.sh
    assert "--configure-llm" in text
    assert "IS_FLAGS" in text
    subprocess.run(["bash", "-n", str(repo / "install.sh")], check=True)


def test_install_flag_surface_is_simplified():
    # One flag per domain: --interscope and --toolchain. The split modes are gone.
    from pathlib import Path

    repo = Path(__file__).resolve().parents[2]
    text = (repo / "install.sh").read_text(encoding="utf-8")
    assert "--interscope" in text
    assert "--toolchain" in text
    assert "--interscope-only" not in text
    assert "--interscope-toolchains" not in text
    assert "--toolchain-install" not in text
    # --toolchain now installs when components are missing, then verifies
    assert 'MODE="toolchain"' in text
    assert 'bash "$ROOT/scripts/toolchain.sh"' in text
    assert "verifying portable toolchain" in text


def test_interscope_configure_llm_option():
    from pathlib import Path

    repo = Path(__file__).resolve().parents[2]
    text = (repo / "scripts" / "interscope.sh").read_text(encoding="utf-8")
    assert "--configure-llm" in text
    assert "configure_llm()" in text
    # provider presets use env-var substitution (not a baked-in key)
    assert "deepseek-chat" in text
    assert "DEEPSEEK_API_KEY" in text
    assert "${" in text
