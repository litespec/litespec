# tests/integration/test_iou_block_wiring.py
#
# Model-level wiring between the io_uring ring core (REQ_iou_submit_001) and the
# block-bridge backend (REQ_rhfs_block_001): READ/WRITE submissions dispatch
# through the backend, completions return in submission order with the real
# results, and the no-lost-completion discipline holds across the bridge.

import shutil
import subprocess
import textwrap
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
TARGET = REPO / "targets" / "rliteos"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")


def _rustc(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["rustc", "--edition", "2021", *args], capture_output=True, text=True)


def test_iou_submissions_dispatch_through_the_block_bridge():
    iou = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_io_uring",
        "-D",
        "warnings",
        str(TARGET / "io_uring" / "src" / "lib.rs"),
        "-o",
        "/tmp/libwiring_iou.rlib",
    )
    assert iou.returncode == 0, iou.stderr[:800]
    bb = _rustc(
        "--crate-type",
        "lib",
        "--crate-name",
        "rliteos_fs_block_bridge",
        "-D",
        "warnings",
        str(TARGET / "block-bridge" / "src" / "lib.rs"),
        "-o",
        "/tmp/libwiring_bb.rlib",
    )
    assert bb.returncode == 0, bb.stderr[:800]

    scenario = textwrap.dedent("""
        extern crate alloc;
        extern crate rliteos_fs_block_bridge as bb;
        extern crate rliteos_io_uring as iou;

        fn main() {
            use bb::BlockBackend;
            let mut rings = iou::Rings::new(4);
            let mut backend = bb::MemBackend::new(bb::Tier::PersistentSlow, 4, 64);
            let mut dispatch: alloc::vec::Vec<(u64, iou::Op)> = alloc::vec::Vec::new();

            // WRITE: payload through the bridge.
            let w = rings.submit(iou::Op::Write { fd: 0, buf: 0, len: 4 }).unwrap();
            dispatch.push((w, iou::Op::Write { fd: 0, buf: 0, len: 4 }));
            // READ: the payload comes back.
            let r = rings.submit(iou::Op::Read { fd: 0, buf: 0, len: 4 }).unwrap();
            dispatch.push((r, iou::Op::Read { fd: 0, buf: 0, len: 4 }));
            // NOP: barrier, still completes.
            let n = rings.submit(iou::Op::Nop).unwrap();
            dispatch.push((n, iou::Op::Nop));
            // The fourth slot is still open; fill it and dispatch it too.
            let n4 = rings.submit(iou::Op::Nop).unwrap();
            dispatch.push((n4, iou::Op::Nop));
            assert!(rings.submit(iou::Op::Nop).is_err(), "a full SQ rejects");

            for (seqno, op) in dispatch {
                let result = match op {
                    iou::Op::Write { .. } => {
                        backend.write(bb::BlockId(0), &[0xDE, 0xAD, 0xBE, 0xEF]).unwrap() as u32
                    }
                    iou::Op::Read { .. } => {
                        let mut buf = [0u8; 64];
                        let n = backend.read(bb::BlockId(0), &mut buf).unwrap();
                        assert_eq!(&buf[..4], &[0xDE, 0xAD, 0xBE, 0xEF], "the write is visible");
                        n as u32
                    }
                    iou::Op::Nop => 0,
                };
                assert!(rings.complete(seqno, result), "each submission completes exactly once");
            }
            let drained = rings.drain();
            assert_eq!(drained.len(), 4, "every submission completed, none lost");
            assert_eq!(drained[0].seqno, w, "completion order equals submission order");
            assert_eq!(drained[1].result, 64, "the read returned the full block (the backend's block size)");
            assert!(rings.drain().is_empty(), "quiet after the batch");
            println!("io_uring→block-bridge wiring: {} completions delivered", drained.len());
        }
    """)
    wiring = Path("/tmp/iou_block_wiring.rs")
    wiring.write_text(scenario, encoding="utf-8")
    r = _rustc(
        "--extern",
        "rliteos_io_uring=/tmp/libwiring_iou.rlib",
        "--extern",
        "rliteos_fs_block_bridge=/tmp/libwiring_bb.rlib",
        str(wiring),
        "-o",
        "/tmp/iou_block_wiring",
    )
    assert r.returncode == 0, r.stderr[:800]
    run = subprocess.run(["/tmp/iou_block_wiring"], capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stderr
    assert "io_uring→block-bridge wiring: 4 completions delivered" in run.stdout
