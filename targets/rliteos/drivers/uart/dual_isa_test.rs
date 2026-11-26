//! Cross-ISA same-logic validation (`REQ_uart_16550_dual_001`): the SAME
//! `UartCore` state machine is exercised over the MMIO binding and the
//! port-mapped binding with scripted device models; the observable register
//! sequences and byte counts must match exactly.
//!
//! Compiled and run by tests/integration/test_uart_bindings.py.

extern crate hal_core;

#[path = "core.rs"]
mod core;

#[path = "bindings/mmio.rs"]
mod mmio_binding;

#[path = "bindings/x86_portio.rs"]
mod portio_binding;

use std::cell::Cell;
use std::sync::{Arc, Mutex};

use hal_core::io::{MmioOp, PortIoOp};

use core::UartCore;

/// Symbolic register operations, shared across bindings for sequence compare.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Op {
    FlagRead,
    DataWrite(u8),
    DataRead,
}

type Log = Arc<Mutex<Vec<Op>>>;

/// Scripted MMIO device: FR word (index 6) follows a script, DR word (index 0)
/// returns scripted RX bytes. Positions use `Cell` because `MmioOp::read32`
/// takes `&self`.
struct ScriptedMmio {
    fr: [u32; 8],
    fr_len: usize,
    fr_pos: Cell<usize>,
    rx: [u8; 4],
    rx_len: usize,
    rx_pos: Cell<usize>,
    log: Log,
}

impl ScriptedMmio {
    fn new(fr: &[u32], rx: &[u8], log: Log) -> Self {
        let mut me = Self {
            fr: [0; 8],
            fr_len: fr.len(),
            fr_pos: Cell::new(0),
            rx: [0; 4],
            rx_len: rx.len(),
            rx_pos: Cell::new(0),
            log,
        };
        me.fr[..fr.len()].copy_from_slice(fr);
        me.rx[..rx.len()].copy_from_slice(rx);
        me
    }
}

impl MmioOp for ScriptedMmio {
    fn read32(&self, offset: u32) -> u32 {
        if offset == 6 {
            let pos = self.fr_pos.get();
            let v = self.fr[pos.min(self.fr_len)];
            if pos + 1 < self.fr_len {
                self.fr_pos.set(pos + 1);
            }
            self.log.lock().unwrap().push(Op::FlagRead);
            v
        } else if offset == 0 {
            let pos = self.rx_pos.get();
            let v = if pos < self.rx_len { self.rx[pos] as u32 } else { 0 };
            self.rx_pos.set(pos + 1);
            self.log.lock().unwrap().push(Op::DataRead);
            v
        } else {
            0
        }
    }

    fn write32(&mut self, offset: u32, value: u32) {
        if offset == 0 {
            self.log.lock().unwrap().push(Op::DataWrite(value as u8));
        }
    }
}

/// Scripted port-I/O device: LSR (0x3FD) follows a script, THR/RBR (0x3F8)
/// returns scripted RX bytes.
struct ScriptedPortIo {
    lsr: [u8; 8],
    lsr_len: usize,
    lsr_pos: Cell<usize>,
    rx: [u8; 4],
    rx_len: usize,
    rx_pos: Cell<usize>,
    log: Log,
}

impl ScriptedPortIo {
    fn new(lsr: &[u8], rx: &[u8], log: Log) -> Self {
        let mut me = Self {
            lsr: [0; 8],
            lsr_len: lsr.len(),
            lsr_pos: Cell::new(0),
            rx: [0; 4],
            rx_len: rx.len(),
            rx_pos: Cell::new(0),
            log,
        };
        me.lsr[..lsr.len()].copy_from_slice(lsr);
        me.rx[..rx.len()].copy_from_slice(rx);
        me
    }
}

impl PortIoOp for ScriptedPortIo {
    fn inb(&self, port: u16) -> u8 {
        if port == 0x3F8 {
            let pos = self.rx_pos.get();
            let v = if pos < self.rx_len { self.rx[pos] } else { 0 };
            self.rx_pos.set(pos + 1);
            self.log.lock().unwrap().push(Op::DataRead);
            v
        } else {
            let pos = self.lsr_pos.get();
            let v = self.lsr[pos.min(self.lsr_len)];
            if pos + 1 < self.lsr_len {
                self.lsr_pos.set(pos + 1);
            }
            self.log.lock().unwrap().push(Op::FlagRead);
            v
        }
    }

    fn outb(&mut self, port: u16, value: u8) {
        if port == 0x3F8 {
            self.log.lock().unwrap().push(Op::DataWrite(value));
        }
    }
}

const TXFE_RXFE_READY: u32 = (1 << 7) | (1 << 4);
const THRE_DR_READY: u8 = (1 << 5) | (1 << 0);

/// One scenario: transmit two bytes, receive two bytes, flush.
fn run_scenario(core: &mut UartCore<impl core::UartRegisterSet>) -> (usize, usize, usize) {
    core.write_byte(0x41);
    core.write_byte(0x42);
    let _a = core.read_byte();
    let _b = core.read_byte();
    core.flush();
    (core.tx_count, core.rx_count, core.fifo_used)
}

#[test]
fn same_logic_across_mmio_and_portio_bindings() {
    let log_m: Log = Arc::new(Mutex::new(Vec::new()));
    let log_p: Log = Arc::new(Mutex::new(Vec::new()));

    let mmio = ScriptedMmio::new(&[TXFE_RXFE_READY], &[0x58, 0x59], log_m.clone());
    let portio = ScriptedPortIo::new(&[THRE_DR_READY], &[0x58, 0x59], log_p.clone());

    let mut core_m = UartCore::new(mmio_binding::MmioUart::new(mmio));
    let mut core_p = UartCore::new(portio_binding::PortIoUart::new(portio));

    let (tx_m, rx_m, fifo_m) = run_scenario(&mut core_m);
    let (tx_p, rx_p, fifo_p) = run_scenario(&mut core_p);

    assert_eq!((tx_m, rx_m, fifo_m), (2, 2, 0), "mmio counts + flush");
    assert_eq!((tx_m, rx_m, fifo_m), (tx_p, rx_p, fifo_p), "identical counts across bindings");

    let writes = |log: &Log| -> Vec<u8> {
        log.lock()
            .unwrap()
            .iter()
            .filter_map(|op| match op {
                Op::DataWrite(v) => Some(*v),
                _ => None,
            })
            .collect()
    };
    assert_eq!(writes(&log_m), vec![0x41, 0x42], "mmio write sequence");
    assert_eq!(writes(&log_p), vec![0x41, 0x42], "portio write sequence — same logic");
}

#[test]
fn blocking_tx_waits_until_tx_ready() {
    // FR script: not ready, then ready — the core must poll until TXFE.
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let mmio = ScriptedMmio::new(&[0, TXFE_RXFE_READY], &[], log.clone());
    let mut core = UartCore::new(mmio_binding::MmioUart::new(mmio));
    core.write_byte(0x5A);
    assert_eq!(core.tx_count, 1, "the write completes after the wait");
    let flag_reads = log.lock().unwrap().iter().filter(|op| **op == Op::FlagRead).count();
    assert!(flag_reads >= 2, "the core polled the flag until ready");
}

#[test]
fn free_reclaims_resource_handles() {
    // REQ_hal_wrapper_001: free consumes the wrapper and returns the handles.
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let mmio = ScriptedMmio::new(&[TXFE_RXFE_READY], &[], log);
    let core = UartCore::new(mmio_binding::MmioUart::new(mmio));
    let binding = core.free();
    let _regs = binding.free(); // raw MMIO handle reclaimed

    let portio = ScriptedPortIo::new(&[THRE_DR_READY], &[], Arc::new(Mutex::new(Vec::new())));
    let core = UartCore::new(portio_binding::PortIoUart::new(portio));
    let binding = core.free();
    let _ports = binding.free(); // raw port handle reclaimed
}
