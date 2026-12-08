# tests/integration/test_interop_gate.py
#
# The gated daemon-interop regression test (the R187 gap 1's answer): when a
# real klnk-daemon binary is available (the KLNK_DAEMON env var — the eco2
# scenario), the PURE-rliteos client (the requests AND the responses through
# the rliteos stack) drives it; otherwise the test skips with the reason. The
# local surrogate stays the exact-hex pin in test_control_transport_core.py.

import os
import shutil
import subprocess
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
CORE = REPO / "targets" / "rliteos" / "control_transport" / "core.rs"

pytestmark = pytest.mark.skipif(shutil.which("rustc") is None, reason="rustc not available")

CLIENT = """
use control_transport::{decode_response, encode_frame, encode_payload, Payload, HEADER_SIZE};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

fn send_frame(stream: &mut UnixStream, payload: &Payload) {
    let mut pb = [0u8; 128];
    let pn = encode_payload(payload, &mut pb).unwrap();
    let mut fb = [0u8; 128];
    let fn_ = encode_frame(&pb[..pn], &mut fb, 0).unwrap();
    stream.write_all(&fb[..fn_]).unwrap();
    stream.flush().unwrap();
}

fn recv_ack(stream: &mut UnixStream) -> bool {
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf).unwrap();
    assert!(n >= HEADER_SIZE);
    assert_eq!(buf[0], 1, "the version");
    let len = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
    let (resp, used) = decode_response(&buf[HEADER_SIZE..]).unwrap();
    assert_eq!(used, len, "the payload length matches");
    resp.success
}

fn main() {
    let socket = std::env::args().nth(1).unwrap();
    let mut stream = UnixStream::connect(&socket).expect("the socket connects");
    send_frame(&mut stream, &Payload::Heartbeat { node_id: 7, timestamp: 9 });
    assert!(recv_ack(&mut stream));
    send_frame(&mut stream, &Payload::RegionRegister { pid: 4242, vaddr: 0x7fff_3000_0000, size: 2097152, flags: 0, owner: 0 });
    assert!(recv_ack(&mut stream));
    send_frame(&mut stream, &Payload::RegionRegister { pid: 4242, vaddr: 0x7fff_3000_0000, size: 2097152, flags: 0, owner: 0 });
    assert!(!recv_ack(&mut stream), "the duplicate is rejected");
    send_frame(&mut stream, &Payload::RegionDeregister { pid: 4242, vaddr: 0x7fff_3000_0000 });
    assert!(recv_ack(&mut stream));
    println!("PURE-RLITEOS INTEROP OK");
}
"""


def test_pure_rliteos_client_drives_the_real_daemon(tmp_path):
    daemon = os.environ.get("KLNK_DAEMON")
    if daemon is None or not Path(daemon).exists():
        pytest.skip("no real klnk-daemon binary (set KLNK_DAEMON — the eco2 scenario)")
    socket = str(tmp_path / "control.sock")
    r = subprocess.run(
        [
            "rustc",
            "--edition",
            "2021",
            "--crate-type",
            "lib",
            "--crate-name",
            "control_transport",
            "-D",
            "warnings",
            str(CORE),
            "-o",
            str(tmp_path / "libcontrol_transport.rlib"),
        ],
        capture_output=True,
        text=True,
    )
    assert r.returncode == 0, r.stderr[-400:]
    client = tmp_path / "client.rs"
    client.write_text(CLIENT, encoding="utf-8")
    bin_out = tmp_path / "client"
    r = subprocess.run(
        [
            "rustc",
            "--edition",
            "2021",
            "--crate-type",
            "bin",
            "-D",
            "warnings",
            "-L",
            f"dependency={tmp_path}",
            "--extern",
            f"control_transport={tmp_path}/libcontrol_transport.rlib",
            str(client),
            "-o",
            str(bin_out),
        ],
        capture_output=True,
        text=True,
    )
    assert r.returncode == 0, r.stderr[-600:]
    daemon_proc = subprocess.Popen([daemon], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        for _ in range(20):
            if socket.exists():
                break
            import time

            time.sleep(0.25)
        assert socket.exists(), "the daemon's control socket appeared"
        run = subprocess.run([str(bin_out), socket], capture_output=True, text=True, timeout=30)
        assert run.returncode == 0, run.stdout[-400:] + run.stderr[-400:]
        assert "PURE-RLITEOS INTEROP OK" in run.stdout
    finally:
        daemon_proc.terminate()
        daemon_proc.wait(timeout=10)
