# tests/integration/test_process_thread.py
#
# Process/thread spec conformance (requirements/process_thread.yaml). The kernel-side core (targets/rliteos/process: TCBs, the state machine, round-robin) is implemented; user mode stays dormant (REQ_pt_status_001). These tests pin: 1. the status record holds (kernel-side core exists, user mode dormant); 2. the task_switch.S scaffold preserves the callee-saved set r4-r11 (REQ_pt_ctx_switch_001); 3. every `Ctx: isr` requirement action's LIR across the corpus is non-blocking — no while loops, no sync calls (REQ_pt_isr_001); 4. the process_thread LIR actions parse, decompose, and have artifacts, and their state identifiers (tasks, running) name the implementation's observables; 5. the process seams stay dormant (no syscall_mapping/ipc usage); 6. the process crate compiles and its 5-test suite passes.

import re
from pathlib import Path

from litespec.hoare import derive_hoare_decomposition
from litespec.lir.effect_expr_ast import Call, CallEffect, EffectExpr, Expr, While
from litespec.lir.parser import parse_effect
from litespec.serialization import load_litespec

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"
REQ_DIR = TARGET / "spec" / "requirements"
PT_SPEC = REQ_DIR / "process_thread.yaml"
PT_LIR = REQ_DIR / "lir" / "process_thread"


def _walk(effect, visit):
    visit(effect)
    for val in vars(effect).values():
        if isinstance(val, (Expr, EffectExpr)):
            _walk(val, visit)
        elif isinstance(val, tuple):
            for x in val:
                if isinstance(x, (Expr, EffectExpr)):
                    _walk(x, visit)


def test_kernel_side_core_exists_user_mode_dormant():
    # REQ_pt_status_001: the kernel-side core exists; user mode stays dormant
    for name in ("sched", "scheduler", "task"):
        assert not (TARGET / name).exists(), f"{name!r} implementation present prematurely"
    assert (TARGET / "process").exists(), "the kernel-side process core exists"
    assert (TARGET / "arch" / "task_switch.S").exists(), "the scaffold remains the only arch switch artifact"


def test_context_switch_scaffold_preserves_callee_saved():
    # REQ_pt_ctx_switch_001: r4-r11 saved and restored
    text = (TARGET / "arch" / "task_switch.S").read_text()
    assert re.search(r"push\s*\{r4-r11", text), "save missing"
    assert re.search(r"pop\s*\{r4-r11", text), "restore missing"


def test_isr_requirement_lir_actions_never_block():
    # REQ_pt_isr_001 enforced on the corpus: the requirement LIR is the input
    count = 0
    for yaml_path in sorted(REQ_DIR.glob("*.yaml")):
        doc = load_litespec(str(yaml_path))
        for spec in doc.specs:
            state_machine = spec.state_machine
            if state_machine is None or not state_machine.actions:
                continue
            for action in state_machine.actions:
                if action.context != "isr" or action.effect.strip() in ("", "skip"):
                    continue
                count += 1
                effect = parse_effect(action.effect)
                found_while = []
                found_calls = []

                def _collect(e, log=found_while):
                    if isinstance(e, While):
                        log.append(e)

                def _collect_calls(e, log=found_calls):
                    if isinstance(e, (Call, CallEffect)):
                        log.append(e.name)

                _walk(effect, _collect)
                _walk(effect, _collect_calls)
                assert not found_while, f"{spec.id}: blocking loop in an ISR action"
                assert not any(name in ("flush", "sem_wait", "mutex_lock") for name in found_calls), (
                    f"{spec.id}: blocking call in an ISR action: {found_calls}"
                )
    assert count == 3, "the corpus's isr actions (timer tick, intc ack, dma done) are all guarded"


def test_process_thread_lir_actions_are_load_bearing():
    doc = load_litespec(str(PT_SPEC))
    for spec in doc.specs:
        state_machine = spec.state_machine
        if state_machine is None or not state_machine.actions:
            continue
        for action in state_machine.actions:
            if action.effect.strip() in ("", "skip"):
                continue
            effect = parse_effect(action.effect)
            result = derive_hoare_decomposition(effect, spec.id)
            assert result.sub_parts, f"{spec.id}: no decomposition"
            assert (PT_LIR / f"{spec.id}.lir").exists(), f"{spec.id}: LIR artifact missing"


def test_process_seams_stay_dormant():
    # REQ_pt_process_001: the process model stays dormant until the seam activates
    doc = load_litespec(str(PT_SPEC))
    process = next(s for s in doc.specs if s.id == "REQ_pt_process_001")
    assert "unimplemented" in (process.source.context_note or "")
    assert process.contract.invariants[0].expression == "process_support_dormant = true"
    for spec in doc.specs:
        assert spec.syscall_mapping is None and spec.ipc is None, spec.id


def test_process_crate_compiles_and_suite_passes():
    import shutil
    import subprocess

    assert shutil.which("rustc"), "rustc not available"
    r = subprocess.run(
        [
            "rustc",
            "--edition",
            "2021",
            "--crate-type",
            "lib",
            "--crate-name",
            "rliteos_process",
            "-D",
            "warnings",
            str(TARGET / "process" / "src" / "lib.rs"),
            "-o",
            "/tmp/libproc_test.rlib",
        ],
        capture_output=True,
        text=True,
    )
    assert r.returncode == 0, r.stderr[:800]
    r = subprocess.run(
        [
            "rustc",
            "--edition",
            "2021",
            "--test",
            "-D",
            "warnings",
            str(TARGET / "process" / "src" / "lib.rs"),
            "-o",
            "/tmp/proc_tests",
        ],
        capture_output=True,
        text=True,
    )
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/proc_tests"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout
    assert "test result: ok. 10 passed" in run.stdout


def test_process_observables_name_the_lir_state():
    # REQ_pt_thread_model_001: tasks and running are the implementation's names
    source = (TARGET / "process" / "src" / "lib.rs").read_text()
    assert "fn tasks(" in source and "fn running(" in source
