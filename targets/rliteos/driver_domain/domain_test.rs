//! Driver-domain conformance tests, discharging the driver_domain.yaml
//! requirements: probe argmax, stale-generation commits, dependency wakeups,
//! children-first exclusive teardown.
//!
//! Compiled and run by tests/integration/test_driver_domain.py.

extern crate driver_domain;

use driver_domain::*;

struct MockDriver {
    name: &'static str,
    accepts: bool,
}

impl DriverOps for MockDriver {
    fn name(&self) -> &'static str {
        self.name
    }

    fn probe(&self, _device: DeviceId) -> bool {
        self.accepts
    }
}

static LOW: MockDriver = MockDriver { name: "low", accepts: true };
static HIGH: MockDriver = MockDriver { name: "high", accepts: true };
static PROVIDER: MockDriver = MockDriver { name: "provider", accepts: true };
static DEPENDENT: MockDriver = MockDriver { name: "dependent", accepts: true };

fn desc(id: u32, name: &'static str, devices: &'static [DeviceId], depends: &'static [DeviceId], provides: Option<u32>, score: u32) -> DriverDescriptor {
    DriverDescriptor { id: DriverId(id), name, devices, depends_on: depends, provides: provides.map(DeviceId), score }
}

#[test]
fn probe_binds_highest_scoring_unattempted_driver() {
    let mut reg = Registry::new(1);
    reg.register(desc(1, "low", &[DeviceId(0)], &[], None, 10), &LOW);
    reg.register(desc(2, "high", &[DeviceId(0)], &[], None, 90), &HIGH);

    let plan = reg.start_probe();
    assert_eq!(plan.candidates, vec![(DeviceId(0), vec![DriverId(2), DriverId(1)])], "candidates ordered by score");
    let ok = reg.commit(ProbeResult { generation: plan.generation, bindings: vec![(DeviceId(0), DriverId(2))] });
    assert!(ok);
    assert_eq!(reg.bound(DeviceId(0)), Some(DriverId(2)), "argmax bound (REQ_dd_probe_001)");
    assert!(reg.is_attempted(DeviceId(0), DriverId(2)), "bound implies attempted");
}

#[test]
fn stale_generation_commits_are_discarded() {
    let mut reg = Registry::new(1);
    reg.register(desc(1, "a", &[DeviceId(0)], &[], None, 10), &LOW);

    let plan = reg.start_probe();
    // the registry changes after the plan was computed: the result is stale
    reg.register(desc(2, "b", &[DeviceId(0)], &[], None, 20), &HIGH);
    let ok = reg.commit(ProbeResult { generation: plan.generation, bindings: vec![(DeviceId(0), DriverId(1))] });
    assert!(!ok, "stale commit rejected (REQ_dd_probe_002)");
    assert_eq!(reg.bound(DeviceId(0)), None);

    let fresh = reg.start_probe();
    let ok = reg.commit(ProbeResult { generation: fresh.generation, bindings: vec![(DeviceId(0), DriverId(2))] });
    assert!(ok && reg.bound(DeviceId(0)) == Some(DriverId(2)), "fresh plan commits");
}

#[test]
fn dependency_wakeups_are_order_independent() {
    // PROVIDER binds device 0 and provides it; DEPENDENT binds device 1 and
    // depends on device 0. Notify-before-park and park-before-notify must both
    // end with the dependent bound (no lost wakeup, REQ_dd_depend_001).
    for notify_first in [true, false] {
        let mut reg = Registry::new(2);
        reg.register(desc(1, "provider", &[DeviceId(0)], &[], Some(0), 10), &PROVIDER);
        reg.register(desc(2, "dependent", &[DeviceId(1)], &[DeviceId(0)], None, 10), &DEPENDENT);

        let plan = reg.start_probe();
        reg.commit(ProbeResult { generation: plan.generation, bindings: vec![(DeviceId(0), DriverId(1))] });

        if notify_first {
            reg.notify_provider_available(DeviceId(0));
            assert_eq!(reg.park(DeviceId(1)), ParkOutcome::Retry, "deps satisfied at park time");
        } else {
            assert_eq!(reg.park(DeviceId(1)), ParkOutcome::Retry, "deps satisfied at park time");
            reg.notify_provider_available(DeviceId(0));
        }

        let plan = reg.start_probe();
        assert!(plan.candidates.contains(&(DeviceId(1), vec![DriverId(2)])), "dependent retried (order {})", !notify_first);
        reg.commit(ProbeResult { generation: plan.generation, bindings: vec![(DeviceId(1), DriverId(2))] });
        assert_eq!(reg.bound(DeviceId(1)), Some(DriverId(2)), "dependent bound (notify_first={})", notify_first);
    }
}

#[test]
fn teardown_is_exclusive_and_children_first() {
    let mut reg = Registry::new(2);
    reg.register(desc(1, "provider", &[DeviceId(0)], &[], Some(0), 10), &PROVIDER);
    reg.register(desc(2, "dependent", &[DeviceId(1)], &[DeviceId(0)], None, 10), &DEPENDENT);

    let plan = reg.start_probe();
    reg.commit(ProbeResult { generation: plan.generation, bindings: vec![(DeviceId(0), DriverId(1))] });
    let plan = reg.start_probe();
    reg.commit(ProbeResult { generation: plan.generation, bindings: vec![(DeviceId(1), DriverId(2))] });

    let freed = reg.teardown(DeviceId(0)).expect("exclusive claim granted");
    assert_eq!(freed, vec![DriverId(2), DriverId(1)], "children first (REQ_dd_lifecycle_001)");
    assert_eq!(reg.teardowns, vec![DriverId(2), DriverId(1)], "free order recorded");
    assert_eq!(reg.bound(DeviceId(0)), None);
    assert!(reg.teardown(DeviceId(0)).is_none(), "nothing left to tear down");
}
