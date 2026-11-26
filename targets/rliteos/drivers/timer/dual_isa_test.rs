//! Cross-ISA same-logic validation for the timer core: the SAME `TimerCore`
//! state machine over the MMIO binding and the port-I/O binding produces
//! identical compare/ack register sequences and identical countdown state.

extern crate hal_core;

#[path = "core.rs"]
mod core;

#[path = "bindings/mmio.rs"]
mod mmio_binding;

#[path = "bindings/x86_portio.rs"]
mod portio_binding;

use std::sync::{Arc, Mutex};

use hal_core::io::{MmioOp, PortIoOp};

use core::TimerCore;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Op {
    Compare(u64),
    Ack,
}

type Log = Arc<Mutex<Vec<Op>>>;

struct ScriptedMmio {
    log: Log,
}

impl MmioOp for ScriptedMmio {
    fn read32(&self, _offset: u32) -> u32 {
        0
    }

    fn write32(&mut self, offset: u32, value: u32) {
        match offset {
            0 => self.log.lock().unwrap().push(Op::Ack),
            1 => self.log.lock().unwrap().push(Op::Compare(value as u64)),
            _ => {}
        }
    }
}

struct ScriptedPortIo {
    log: Log,
}

impl PortIoOp for ScriptedPortIo {
    fn inb(&self, _port: u16) -> u8 {
        0
    }

    fn outb(&mut self, port: u16, value: u8) {
        match port {
            0x20 => self.log.lock().unwrap().push(Op::Ack),
            0x40 => self.log.lock().unwrap().push(Op::Compare(value as u64)),
            _ => {}
        }
    }
}

#[test]
fn same_logic_across_mmio_and_portio_bindings() {
    let log_m: Log = Arc::new(Mutex::new(Vec::new()));
    let log_p: Log = Arc::new(Mutex::new(Vec::new()));

    let mut t_m = TimerCore::new(mmio_binding::MmioTimer::new(ScriptedMmio { log: log_m.clone() }));
    let mut t_p = TimerCore::new(portio_binding::PortIoTimer::new(ScriptedPortIo { log: log_p.clone() }));

    macro_rules! scenario {
        ($t:expr) => {{
            assert!($t.set_periodic(3).is_ok(), "REQ_timer_set_001: ticks' = period");
            assert_eq!($t.ticks, 3);
            $t.handle_tick();
            $t.handle_tick();
            assert_eq!($t.ticks, 1);
            $t.handle_tick(); // zero: ack + reload (REQ_timer_tick_001)
            assert_eq!($t.ticks, 3, "period reloaded");
            $t.cancel(); // REQ_timer_set_002
            assert_eq!($t.ticks, 0);
            assert!($t.set_periodic(0).is_err(), "Pre: period > 0 (REQ_timer_set_001)");
        }};
    }
    scenario!(t_m);
    scenario!(t_p);

    let seq = |log: &Log| log.lock().unwrap().clone();
    let expected = vec![Op::Compare(3), Op::Ack, Op::Compare(3)];
    assert_eq!(seq(&log_m), expected, "mmio compare/ack sequence");
    assert_eq!(seq(&log_p), expected, "portio compare/ack sequence — same logic");
}


#[test]
fn free_reclaims_resource_handles() {
    let t = TimerCore::new(mmio_binding::MmioTimer::new(ScriptedMmio { log: Arc::new(Mutex::new(Vec::new())) }));
    let binding = t.free();
    let _regs = binding.free();

    let t = TimerCore::new(portio_binding::PortIoTimer::new(ScriptedPortIo { log: Arc::new(Mutex::new(Vec::new())) }));
    let binding = t.free();
    let _ports = binding.free();
}
