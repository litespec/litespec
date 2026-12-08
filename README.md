# LiteSpec

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![python-ci](https://github.com/litespec/litespec/actions/workflows/python-ci.yml/badge.svg)](https://github.com/litespec/litespec/actions/workflows/python-ci.yml)

LiteSpec is a unified software-level specification and lowering framework:

```
C source ──► LIR ──► Rust ──► ISIR ──► InterScope (ITP / model checking)
```

ISIR proof obligations are discharged by [InterScope](https://github.com/ywci/interscope).

It lowers real LiteOS-A / OpenHarmony kernel code (task, scheduler, timer, mutex,
memory, IPC, the ARM arch-MMU, and the VFS operations) to a word-addressable
Rust port (`rliteos`),
with layered equivalence checking over five seams
(C↔LIR, LIR↔Unsafe, Unsafe↔Safe, LIR↔ISIR, Safe↔ISIR) and
arch-neutral interface contracts for cross-arch (ARM/x86/RISC-V) conformance.

## 🧱 LIR

**LIR** (LiteSpec Intermediate Representation) is the central IR between the C
source and the Rust port. Its semantics is a labelled transition system
`(Σ, Init, →)`, with two node families:

- **`Expr`** (pure) — `IntLit`, `BoolLit`, `Var`, `Call`, `BinOp`, `Not`,
  `Compare`, `Field`, `Deref`, `AddrOf`, `Index`, `Ternary`.
- **`EffectExpr`** (side-effecting) — `Sequence`, `Assign`, `SetUpdate`, `Skip`,
  `Conditional`, `Let`, `Quantified`, `Choice`, `While`, `ForRange`, `ForC`,
  `DoWhile`, `LabeledBlock`/`BreakLabel`, `Iterator`, `CallEffect`, `Guard`,
  `Return`.

A few examples:

| node | example |
|---|---|
| `IntLit` / `Var` | `IntLit(42)` / `Var("x")` |
| `BinOp` | `BinOp(Var("x"), "+", Var("y"))` |
| `Field` / `Deref` / `AddrOf` | `Field(Var("p"), "next")` / `Deref(Var("p"))` / `AddrOf(Var("x"))` |
| `Assign` | `Assign("x", IntLit(1))` |
| `Sequence` | `Sequence([s1, s2])` |
| `Conditional` | `Conditional(cond, then_, else_)` |
| `CallEffect` | `CallEffect("LOS_MemAlloc", [Var("pool"), Var("size")])` |
| `Choice` (spec-only nondeterminism) | `choose n : Nat in 0..fifo_depth, body` — the environment picks any `n` in the domain |

The word model is parameterized by `word_bits` (32 or 64): it drives `Nat` →
`u32`/`u64` in the Rust lowering, the interpreter's arithmetic mask, and the
memory/pointer model. A scope model provides `fv`/`bound`/`substitute`/
typing-context, and `litespec.lir.wellformedness` checks well-formedness.

Pipeline role:

```
C ──extract──► LIR ──lower──► Rust (unsafe) ──► Rust (safe) ──abstract──► ISIR
```

Each seam is checked independently: C↔LIR, LIR↔Unsafe, Unsafe↔Safe, LIR↔ISIR,
Safe↔ISIR. Pure fragments are differentially executed against compiled C and
against the emitted Rust; impure functions get a multiset C↔LIR conformance
check; the safe wrapper is differentially verified against the LIR
interpreter; and ISIR rules are checked against the LIR-derived actions.

The Rust lowering has two stages: **unsafe Rust** is the direct, raw-pointer
translation of the C — `unsafe` blocks and `read_volatile`/`write_volatile` MMIO
that preserve the C memory/pointer semantics — and **safe Rust** wraps that core
in a safe interface with explicit invariants. The `Unsafe↔Safe` seam proves the
two are observationally equivalent.

## 📋 Requirements-first target development

`targets/rliteos/spec/requirements/` holds the requirement corpus as uniform
**YAML requirement documents** (one per module: HAL, driver domains, VFS,
ramfs, RHFS, driver domain, kernel/user boundary, process/thread model).
Requirement LIR actions are generated into `spec/requirements/lir/` by
`./run.sh requirements-lir`, and the target crates are implemented spec-first
against them — hal-core → hal-arch-{arm,riscv,x86} → driver cores
(uart/timer/intc/gpio/dma/flash) → driver-domain registry → vfs-core → ramfs →
block-bridge → rhfs → kernel_mm → process → vmm → uffd → io_uring → ebpf_lite →
resource-limits — each with a conformance suite pinning compile, behavior, and
LIR traceability (`tests/integration/test_*.py`), plus cross-domain wiring
suites and the Path A extraction of real LiteOS-A VFS functions.

Beyond the kernel core, the corpus drives the **syscall layer** — `syscall/`
(the frozen Linux-style dispatch table, the errno ABI, and the three services:
userfaultfd, io_uring, bpf) with its companion crates `libc`, `pagemmu`,
`executor`, `config`, `control_plane`, `daemon`, and `control_transport` — and
the **std-lite**: a Rust `std` for the rliteos target whose backend is the
seam-bound hooks (`toolchain/{aarch64,riscv64,x86_64}-unknown-rliteos.json`), on which the klnk stack compiles unchanged via
`-Z build-std`.

## 📦 Install

```bash
./install.sh                    # full install: Python env (uv) + Rust toolchain + InterScope
./install.sh --python-only      # just the Python environment (uv)
./install.sh --interscope       # InterScope (clone → deps → proof toolchains → smoke verify)
./install.sh --interscope --skip-toolchains   # InterScope without opam/Kōika/ACL2
./install.sh --toolchain        # verify the workspace toolchain; install anything missing
./install.sh --clean            # clean build artifacts
./install.sh --configure-llm [--configure-llm=<provider>]   # LLM client auto-config (default: on)
./install.sh --no-configure-llm # keep the InterScope clone's default LLM config
```

Flags outside this surface are rejected with exit 2.

The portable toolchain (clang/lld, `armv7a-none-eabi` and
`riscv64gc-unknown-none-elf` Rust stds, qemu for ARM + RISC-V) is activated
with `source scripts/dev-env.sh`; ACL2 (the strict ISIR prover gate) is
provisioned separately via Homebrew. The std-lite's custom targets use the
nightly toolchain's `-Z build-std`.

## 🛠️ Commands

Everything goes through `./run.sh <command> [args]`. The portable toolchain is
auto-activated for the commands that need it.

| command | description |
|---|---|
| `validate`, `extract`, `lower`, `lower-to-rust` | validate a spec → extract C→LIR → emit Rust (`lower` is an alias of `lower-to-rust`); `extract`/`emit-isir`/`lower-to-rust` take `--dump-lir` to write the LIR dump (`.lir`, `litespec-lir/1` JSON) |
| `decompose`, `emit-isir`, `verify` | Hoare decomposition → emit `.isir` → verify a ported target |
| `verify-ec`, `verify-isir`, `verify-contracts` | equivalence checking / InterScope property check / interface contracts |
| `conformance` | conformance check |
| `coverage`, `generate-tests`, `generate-combined` | coverage / generate tests / combined C source |
| `pipeline`, `isir-completeness`, `ec-completeness` | run the pipeline / ISIR completeness / EC completeness |
| `requirements-lir` | generate deterministic LIR artifacts from every requirement-spec action (`spec/requirements/lir/<module>/<req>.lir`) |
| `build-gn`, `repo-init` | OpenHarmony `BUILD.gn` / repo manifest |
| `fetch-source`, `test`, `format`, `shell` | fetch sources / run tests / format / shell |
| **Target** (delegates to `targets/<port>/run.sh`) | |
| `build` | emit → compile → assemble → link → `build/<port>.elf` |
| `qemu` | build + boot in QEMU |
| `riscv-qemu` | build + boot the RISC-V QEMU `virt` image (`targets/rliteos/run-riscv.sh`) |
| `x86-qemu` | build + boot the x86 Multiboot image (`targets/rliteos/run-x86.sh`) |
| `aarch64-qemu` | build + boot the AArch64 QEMU `virt` image (`targets/rliteos/run-aarch64.sh`) |
| `asm` | assemble the arch `.S` files |
| `clean` | caches + artifacts + `third_party/` (keeps `.venv`/`.tools`); `--all` = full repo reset |

## 📖 Glossary

| term | meaning |
|---|---|
| `fv` / `bound` | free variables / bound (binding) variables of an expression |
| `substitute` | capture-avoiding substitution |
| `word_bits` | machine word width (32 or 64) |
| `Nat` | the machine-word integer type (`u32`/`u64`) |
| EC-complete | all equivalence-checking seams discharged |
| ISIR-complete | every in-scope function has an emitted `.isir` |

## 📄 License

MIT Licensed - See [LICENSE](LICENSE) for details.

