# tests/integration/test_gpio_core.py
#
# GPIO core conformance (requirements/drivers_gpio.yaml).

import shutil
import subprocess
from pathlib import Path

import pytest

from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
GPIO = TARGET / "drivers" / "gpio" / "core.rs"
GPIO_SPEC = TARGET / "spec" / "requirements" / "drivers_gpio.yaml"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_gpio_core_compiles():
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_gpio",
        "-D",
        "warnings",
        str(GPIO),
        "-o",
        "/tmp/libgpio_test.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]


def test_gpio_contract_suite_passes():
    r = _rustc("--test", "-D", "warnings", str(GPIO), "-o", "/tmp/gpio_tests")
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/gpio_tests"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout
    assert "test result: ok. 3 passed" in run.stdout


def test_gpio_observables_name_the_lir_state():
    doc = load_litespec(str(GPIO_SPEC))
    names = {sv.name for s in doc.specs if s.state_machine for sv in s.state_machine.state_variables}
    assert {"pin_state", "pin_mode"} <= names
    source = GPIO.read_text()
    assert "fn pin_state(" in source and "fn pin_mode(" in source


def test_gpio_compiles_for_armv7a_none_eabi_if_std_present():
    targets = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True).stdout
    if "armv7a-none-eabi" not in targets:
        pytest.skip("armv7a-none-eabi std not installed")
    r = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_gpio",
        "-D",
        "warnings",
        "--target",
        "armv7a-none-eabi",
        str(GPIO),
        "-o",
        "/tmp/libgpio_arm.rlib",
    )
    assert r.returncode == 0, r.stderr[:800]
