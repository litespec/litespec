//! `ebpf_lite` — the probe registry and bounded-execution discipline
//! (requirements/ebpf_lite.yaml, Phase V4).
//!
//! REQ_ebpf_status_001: eBPF-lite is requirements-first — Virthub's own
//! klnk-ebpf is simulated, and this domain matches that honesty. Implemented
//! now, host-testable without user space:
//!
//! * [`Registry`] — attach/detach on named events with rejection rules
//!   (REQ_ebpf_probe_001);
//! * probes are observers with a step budget — they never mutate kernel
//!   state and over-budget probes are terminated (REQ_ebpf_isolate_001);
//! * [`stride_report`] — the first consumer shape: consecutive-run reporting
//!   on the UFFD fault sequence (REQ_ebpf_stride_001).
//!
//! The bytecode engine and the verifier-lite stay dormant (REQ_ebpf_prereq_001).

#![no_std]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

/// One named kernel event with its payload (the `uffd_fault` shape is the
/// stride consumer's input).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub name: &'static str,
    pub payload: u32,
}

/// A probe's step budget: probes are bounded (REQ_ebpf_isolate_001).
pub struct Budget {
    remaining: u32,
    exhausted: bool,
}

impl Budget {
    /// Consume steps; false once the budget is exhausted (the exhaustion is
    /// sticky — a probe that hit the cap is terminated, report or not).
    pub fn consume(&mut self, steps: u32) -> bool {
        if self.exhausted || steps > self.remaining {
            self.exhausted = true;
            return false;
        }
        self.remaining -= steps;
        true
    }

    /// Remaining steps.
    pub fn remaining(&self) -> u32 {
        self.remaining
    }

    /// True once the cap was hit.
    pub fn exhausted(&self) -> bool {
        self.exhausted
    }
}

/// A probe report (the stride run length, for the first consumer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub value: u32,
}

/// A probe: an observer over an event with a step budget. It returns a report
/// or nothing; it cannot mutate kernel state (the only inputs are the event
/// payload and the budget).
pub type Probe = fn(&Event, &mut Budget) -> Option<Report>;

/// The probe registry (REQ_ebpf_probe_001).
pub struct Registry {
    events: BTreeMap<&'static str, Probe>,
}

impl Registry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self { events: BTreeMap::new() }
    }

    /// Attach a probe to a named event. Unknown events and duplicate attaches
    /// are rejected (REQ_ebpf_probe_001).
    pub fn attach(&mut self, event: &'static str, probe: Probe) -> Result<(), ()> {
        if !is_known_event(event) || self.events.contains_key(event) {
            return Err(());
        }
        self.events.insert(event, probe);
        Ok(())
    }

    /// Detach a probe; idempotent (REQ_ebpf_probe_001).
    pub fn detach(&mut self, event: &'static str) {
        self.events.remove(event);
    }

    /// Fire one event: every attached probe observes it under its step
    /// budget; over-budget probes are terminated instead of reporting.
    pub fn fire(&mut self, event: Event, budget: u32) -> Vec<Result<Report, ()>> {
        let mut out = Vec::new();
        let probe = match self.events.get(event.name) {
            Some(probe) => *probe,
            None => return out,
        };
        let mut budget_state = Budget { remaining: budget, exhausted: false };
        match probe(&event, &mut budget_state) {
            Some(report) if !budget_state.exhausted() => out.push(Ok(report)),
            _ => out.push(Err(())), // terminated: over budget, or no report path
        }
        out
    }
}

/// The known event namespace (kernel-side hooks; the UFFD fault path is the
/// stride consumer's attach point).
pub fn is_known_event(name: &str) -> bool {
    matches!(name, "uffd_fault" | "uart_rx" | "timer_tick")
}

/// The stride consumer (REQ_ebpf_stride_001): the length of the longest run
/// of consecutive addresses in the UFFD fault sequence.
pub fn stride_report(fault_addrs: &[u32]) -> u32 {
    let mut best = 0u32;
    let mut current = 0u32;
    let mut previous: Option<u32> = None;
    for &addr in fault_addrs {
        if previous == Some(addr.wrapping_sub(1)) {
            current += 1;
        } else {
            current = 1;
        }
        best = best.max(current);
        previous = Some(addr);
    }
    best
}

#[cfg(test)]
mod tests {
    use super::{is_known_event, stride_report, Event, Probe, Registry};
    use alloc::vec::Vec;

    /// REQ_ebpf_probe_001: attach/detach with rejection rules.
    #[test]
    fn attach_detach_rules() {
        let mut registry = Registry::new();
        let probe: Probe = |_event, _budget| None;
        assert!(registry.attach("uart_rx", probe).is_ok());
        assert!(registry.attach("uart_rx", probe).is_err(), "duplicate attach rejected");
        assert!(registry.attach("unknown_event", probe).is_err(), "unknown event rejected");
        registry.detach("uart_rx");
        registry.detach("uart_rx"); // idempotent
        assert!(registry.attach("uart_rx", probe).is_ok(), "re-attach after detach");
    }

    /// REQ_ebpf_isolate_001: probes observe without mutating kernel state —
    /// the payload passes through unchanged.
    #[test]
    fn probes_are_observers() {
        let mut registry = Registry::new();
        let probe: Probe = |event, budget| {
            budget.consume(1);
            Some(super::Report { value: event.payload })
        };
        registry.attach("uffd_fault", probe).unwrap();
        let event = Event { name: "uffd_fault", payload: 0x1234 };
        let results = registry.fire(event, 8);
        assert_eq!(results, Vec::from([Ok(super::Report { value: 0x1234 })]));
        assert_eq!(event.payload, 0x1234, "payload unchanged — observers only");
    }

    /// REQ_ebpf_isolate_001: the step budget caps execution — an over-budget
    /// probe is terminated, not reported.
    #[test]
    fn step_budget_caps_execution() {
        let mut registry = Registry::new();
        let fixed_cost: Probe = |_event, budget| {
            if !budget.consume(2) {
                return None;
            }
            Some(super::Report { value: 1 })
        };
        registry.attach("timer_tick", fixed_cost).unwrap();
        let results = registry.fire(Event { name: "timer_tick", payload: 0 }, 4);
        assert_eq!(results, Vec::from([Ok(super::Report { value: 1 })]), "probe within budget reports");
        let results = registry.fire(Event { name: "timer_tick", payload: 0 }, 1);
        assert_eq!(results, Vec::from([Err(())]), "probe over its budget is terminated");
    }

    /// REQ_ebpf_stride_001: consecutive-run reporting on the fault sequence.
    #[test]
    fn stride_reporting() {
        assert_eq!(stride_report(&[0x1000, 0x1001, 0x1002, 0x2000, 0x2001]), 3);
        assert_eq!(stride_report(&[0x7, 0x9, 0xB]), 1);
        assert_eq!(stride_report(&[]), 0);
    }

    /// The event namespace is explicit before activation.
    #[test]
    fn known_events() {
        assert!(is_known_event("uffd_fault"));
        assert!(is_known_event("uart_rx"));
        assert!(is_known_event("timer_tick"));
        assert!(!is_known_event("not_an_event"));
    }
}
