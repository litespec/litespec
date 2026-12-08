# rliteos — LiteOS-A port board support

`targets/rliteos/` is the self-contained board support for the LiteOS-A → Rust
port (`rliteos`). It holds the target-specific *data* — assembly, linker script,
UART stub, ISIR specs, and the OpenHarmony build template — that the generic
pipeline (`src/litespec/`) consumes via `config/targets/liteos.yaml`.

## The syscall layer

`syscall/` is the Linux-style syscall layer (the frozen dispatch table, the
errno ABI, the three services — userfaultfd, io_uring, and the bpf attach — and
the trap path). Its companion crates are the `libc` wrapper layer, `pagemmu`,
`executor`, `config`, `control_plane`, `daemon`, and `control_transport`; the
requirement corpus lives in `spec/requirements/`.
The boot-level smoke is `board/aarch64_seam_main.rs`, built by
`run-aarch64.sh` (which also builds the plain kernel).

## The std-lite

`toolchain/` holds the custom target specs (`aarch64-unknown-rliteos`,
`riscv64-unknown-rliteos`, `x86_64-unknown-rliteos`) for the std-lite — a
Rust `std` whose backend is the seam-bound hooks.
The klnk stack compiles against it unchanged via `-Z build-std`.

## Commands

```sh
targets/rliteos/install.sh    # install deps (QEMU, armv7a-none-eabi Rust target, clang/ld.lld)
targets/rliteos/run.sh asm    # assemble arch/*.S → build/*.o
targets/rliteos/run.sh build  # assemble + link → build/rliteos.elf
targets/rliteos/run.sh qemu   # build + boot (prints "hello from rliteos")
targets/rliteos/run.sh clean  # remove generated artifacts (build/)
```

The top-level `./run.sh` delegates the target commands (`build`/`qemu`/`asm`) here;
`build-gn` and `fetch-source` live at the top level.

## OpenHarmony integration

`BUILD.gn` is the OpenHarmony `static_library("rliteos")` template: the ported
Rust core is pre-built to `librliteos.a` and linked into the kernel by the `gn`
build. `./run.sh build-gn liteos` emits it from `config/targets/liteos.yaml`.
Wiring it into a full OpenHarmony tree (`repo sync` + `gn gen`/`ninja`) is not yet
exercised here. The portable toolchain (clang/lld/`gn`/qemu) lives under `.tools/`
and is activated by `scripts/dev-env.sh`.
