//! Cross-ISA same-logic validation for the interrupt-controller core: the SAME
//! `IntcCore` state machine over the MMIO binding and the port-I/O binding
//! produces identical enable/disable/EOI sequences and identical dispatch
//! (route) behavior.

extern crate hal_core;

#[path = "core.rs"]
mod core;

#[path = "bindings/mmio.rs"]
mod mmio_binding;

#[path = "bindings/x86_portio.rs"]
mod portio_binding;

use std::sync::{Arc, Mutex};

use hal_core::io::{MmioOp, PortIoOp};

use core::IntcCore;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Op {
    Enable(u32),
    Disable(u32),
    Eoi,
}

type Log = Arc<Mutex<Vec<Op>>>;
type Pending = Arc<Mutex<u64>>;

struct ScriptedMmio {
    pending: Pending,
    log: Log,
}

impl MmioOp for ScriptedMmio {
    fn read32(&self, offset: u32) -> u32 {
        if offset == 2 {
            *self.pending.lock().unwrap() as u32
        } else {
            0
        }
    }

    fn write32(&mut self, offset: u32, value: u32) {
        match offset {
            0 => self.log.lock().unwrap().push(if value != 0 && value & (value - 1) == 0 {
                Op::Enable(value.trailing_zeros())
            } else {
                Op::Disable((!value).trailing_zeros())
            }),
            1 => self.log.lock().unwrap().push(Op::Eoi),
            _ => {}
        }
    }
}

struct ScriptedPortIo {
    pending: Pending,
    log: Log,
}

impl PortIoOp for ScriptedPortIo {
    fn inb(&self, port: u16) -> u8 {
        if port == 0x20 {
            *self.pending.lock().unwrap() as u8
        } else {
            0
        }
    }

    fn outb(&mut self, port: u16, value: u8) {
        match port {
            0x20 => self.log.lock().unwrap().push(Op::Eoi),
            0x21 => {
                if value & 0x80 != 0 {
                    self.log.lock().unwrap().push(Op::Disable((value & 0x7F) as u32));
                } else {
                    self.log.lock().unwrap().push(Op::Enable(value as u32));
                }
            }
            _ => {}
        }
    }
}

/// One scenario through a core: idempotent enable, disable, routed claim
/// (enabled only), EOI.
fn scenario<D: core::IntcDevice>(core: &mut IntcCore<D>, pending: &Pending) -> (u64, u32, u32) {
    *pending.lock().unwrap() = 0;
    assert!(core.enable(3).is_ok());
    assert!(core.enable(3).is_ok()); // idempotent add (REQ_intc_enable_001)
    assert!(core.disable(4).is_ok()); // remove (REQ_intc_disable_001)
    *pending.lock().unwrap() = 1 << 3; // irq 3 pending, enabled → dispatched
    let c1 = core.claim();
    *pending.lock().unwrap() = 1 << 4; // irq 4 pending, disabled → NOT dispatched
    let c2 = core.claim();
    core.ack(3); // EOI (REQ_intc_ack_001)
    (core.enabled, c1.unwrap_or(99), c2.unwrap_or(99))
}

#[test]
fn same_logic_across_mmio_and_portio_bindings() {
    let log_m: Log = Arc::new(Mutex::new(Vec::new()));
    let log_p: Log = Arc::new(Mutex::new(Vec::new()));
    let pend_m: Pending = Arc::new(Mutex::new(0));
    let pend_p: Pending = Arc::new(Mutex::new(0));

    let mut i_m = IntcCore::new(
        mmio_binding::MmioIntc::new(ScriptedMmio { pending: pend_m.clone(), log: log_m.clone() }),
        8,
    );
    let mut i_p = IntcCore::new(
        portio_binding::PortIoIntc::new(ScriptedPortIo { pending: pend_p.clone(), log: log_p.clone() }),
        8,
    );

    let r_m = scenario(&mut i_m, &pend_m);
    let r_p = scenario(&mut i_p, &pend_p);

    assert_eq!(r_m, (1 << 3, 3, 99), "mmio: enabled mask, routed claim, disabled not dispatched");
    assert_eq!(r_m, r_p, "identical behavior across bindings");

    let seq = |log: &Log| log.lock().unwrap().clone();
    let expected = vec![
        Op::Enable(3),
        Op::Enable(3),
        Op::Disable(4),
        Op::Eoi,
    ];
    assert_eq!(seq(&log_m), expected, "mmio enable/disable/EOI sequence");
    assert_eq!(seq(&log_p), expected, "portio sequence — same logic");
}

#[test]
fn invalid_irq_rejected() {
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let pend: Pending = Arc::new(Mutex::new(0));
    let mut core = IntcCore::new(
        mmio_binding::MmioIntc::new(ScriptedMmio { pending: pend, log }),
        8,
    );
    assert!(core.enable(8).is_err(), "Pre: irq in 0..255 (REQ_intc_enable_001)");
}


#[test]
fn free_reclaims_resource_handles() {
    let core = IntcCore::new(
        mmio_binding::MmioIntc::new(ScriptedMmio { pending: Arc::new(Mutex::new(0)), log: Arc::new(Mutex::new(Vec::new())) }),
        8,
    );
    let binding = core.free();
    let _regs = binding.free();

    let core = IntcCore::new(
        portio_binding::PortIoIntc::new(ScriptedPortIo { pending: Arc::new(Mutex::new(0)), log: Arc::new(Mutex::new(Vec::new())) }),
        8,
    );
    let binding = core.free();
    let _ports = binding.free();
}
