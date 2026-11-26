//! rliteos driver domain: registry, probe engine, dependency parking, and
//! lifecycle (`REQ_dd_probe_001`/`002`, `REQ_dd_depend_001`,
//! `REQ_dd_lifecycle_001`, `REQ_dd_dispatch_001`, `REQ_dd_boundary_001`).
//!
//! Dynamic dispatch is confined to the registry/probe boundary (the domain
//! owns `&'static dyn DriverOps`); the driver-core hot paths stay generic.
//! The domain handles only opaque [`DeviceId`]/[`DriverId`] handles — no MMIO,
//! DMA, IRQ, or firmware metadata appears anywhere in this crate
//! (`REQ_dd_boundary_001`).

#![no_std]

extern crate alloc;

use alloc::vec::Vec;

/// An opaque device handle (discovery outcome, no address metadata).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeviceId(pub u32);

/// An opaque driver handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DriverId(pub u32);

/// The probe-time interface of a driver core (dynamic dispatch boundary).
pub trait DriverOps {
    /// The driver's name.
    fn name(&self) -> &'static str;

    /// Probe-time check: returns true when this driver binds to the device.
    fn probe(&self, device: DeviceId) -> bool;
}

/// Registry metadata for one driver (`REQ_dd_dispatch_001`: dyn stays here).
pub struct DriverDescriptor {
    /// The driver's id.
    pub id: DriverId,
    /// The driver's name.
    pub name: &'static str,
    /// The devices this driver can bind to.
    pub devices: &'static [DeviceId],
    /// Provider devices this driver depends on; they must bind first.
    pub depends_on: &'static [DeviceId],
    /// The device this driver provides (for provider/dependent resolution).
    pub provides: Option<DeviceId>,
    /// Probe score; the domain binds the highest-scoring unattempted driver.
    pub score: u32,
}

/// A candidate list produced without holding the registry (`REQ_dd_probe_002`:
/// driver execution happens outside the domain lock).
pub struct ProbePlan {
    /// The registry generation this plan was computed against.
    pub generation: u64,
    /// Per-device candidate driver ids, highest score first.
    pub candidates: Vec<(DeviceId, Vec<DriverId>)>,
}

/// A commit produced after lock-free probe evaluation.
pub struct ProbeResult {
    /// The generation of the plan this result answers.
    pub generation: u64,
    /// Successfully probed (device, driver) bindings to commit.
    pub bindings: Vec<(DeviceId, DriverId)>,
}

/// Parking outcome for a device whose dependencies are unsatisfied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParkOutcome {
    /// Dependencies are already satisfied — retry probing immediately.
    Retry,
    /// Parked until a provider becomes available.
    Parked,
}

struct DeviceEntry {
    bound: Option<DriverId>,
    attempted: Vec<DriverId>,
    tearing_down: bool,
}

/// The driver-domain registry.
pub struct Registry {
    devices: Vec<DeviceEntry>,
    drivers: Vec<(DriverDescriptor, &'static dyn DriverOps)>,
    generation: u64,
    /// Teardown order log: every driver whose core must be freed, in order
    /// (`REQ_dd_lifecycle_001` — the in-kernel callback invokes `core.free()`).
    pub teardowns: Vec<DriverId>,
}

impl Registry {
    /// Create a registry for `device_count` devices.
    pub fn new(device_count: usize) -> Self {
        Self {
            devices: (0..device_count)
                .map(|_| DeviceEntry { bound: None, attempted: Vec::new(), tearing_down: false })
                .collect(),
            drivers: Vec::new(),
            generation: 0,
            teardowns: Vec::new(),
        }
    }

    /// Register a driver core (its ops object stays at the domain boundary).
    pub fn register(&mut self, desc: DriverDescriptor, ops: &'static dyn DriverOps) {
        self.drivers.push((desc, ops));
        self.generation += 1;
    }

    /// The driver currently bound to a device.
    pub fn bound(&self, device: DeviceId) -> Option<DriverId> {
        self.devices[device.0 as usize].bound
    }

    /// True when a driver was already attempted for a device.
    pub fn is_attempted(&self, device: DeviceId, driver: DriverId) -> bool {
        self.devices[device.0 as usize].attempted.contains(&driver)
    }

    /// The driver's ops object (for lock-free probe evaluation).
    pub fn ops(&self, driver: DriverId) -> Option<&'static dyn DriverOps> {
        self.drivers.iter().find(|(d, _)| d.id == driver).map(|(_, ops)| *ops)
    }

    fn deps_satisfied(&self, desc: &DriverDescriptor) -> bool {
        desc.depends_on.iter().all(|p| self.devices[p.0 as usize].bound.is_some())
    }

    /// Compute a lock-free probe plan: for every unbound device, the
    /// highest-score-first list of unattempted drivers whose dependencies are
    /// satisfied (`REQ_dd_probe_001`: argmax over scores).
    pub fn start_probe(&self) -> ProbePlan {
        let mut candidates = Vec::new();
        for (i, entry) in self.devices.iter().enumerate() {
            if entry.bound.is_some() {
                continue;
            }
            let device_id = DeviceId(i as u32);
            let mut list: Vec<(DriverDescriptor, &'static dyn DriverOps)> = self
                .drivers
                .iter()
                .filter(|(d, _)| d.devices.contains(&device_id) && !entry.attempted.contains(&d.id) && self.deps_satisfied(d))
                .map(|(d, ops)| (DriverDescriptor {
                    id: d.id,
                    name: d.name,
                    devices: d.devices,
                    depends_on: d.depends_on,
                    provides: d.provides,
                    score: d.score,
                }, *ops))
                .collect();
            list.sort_by(|a, b| b.0.score.cmp(&a.0.score));
            if !list.is_empty() {
                candidates.push((device_id, list.iter().map(|(d, _)| d.id).collect()));
            }
        }
        ProbePlan { generation: self.generation, candidates }
    }

    /// Commit probe results; stale-generation commits are discarded
    /// (`REQ_dd_probe_002`). On success: the bound driver is marked attempted
    /// (`bound implies attempted`), providers wake their parked dependents.
    pub fn commit(&mut self, result: ProbeResult) -> bool {
        if result.generation != self.generation {
            return false;
        }
        for (device, driver) in result.bindings {
            let entry = &mut self.devices[device.0 as usize];
            if entry.bound.is_some() {
                continue;
            }
            entry.bound = Some(driver);
            entry.attempted.push(driver);
            // wake parked dependents of a provider this driver provides
            if let Some((desc, _)) = self.drivers.iter().find(|(d, _)| d.id == driver) {
                if let Some(provides) = desc.provides {
                    self.retry_parked_dependents(provides);
                }
            }
        }
        self.generation += 1;
        true
    }

    /// Park a device whose dependencies are unsatisfied (`REQ_dd_depend_001`).
    /// Wakeups are state-driven (dependency satisfaction), not event-driven, so
    /// a provider notification can never be lost between park and wait: parking
    /// re-checks satisfaction at park time.
    pub fn park(&mut self, device: DeviceId) -> ParkOutcome {
        // A device is retryable when at least one unattempted driver for it has
        // its dependencies satisfied right now.
        let retryable = self
            .drivers
            .iter()
            .any(|(d, _)| {
                !self.devices[device.0 as usize].attempted.contains(&d.id)
                    && self.deps_satisfied(d)
            });
        if retryable {
            ParkOutcome::Retry
        } else {
            ParkOutcome::Parked
        }
    }

    /// Notify that a provider device became available: retry parked dependents.
    /// State-driven — ordering relative to `park` cannot lose a wakeup.
    pub fn notify_provider_available(&mut self, provider: DeviceId) {
        self.retry_parked_dependents(provider);
    }

    fn retry_parked_dependents(&mut self, provider: DeviceId) {
        // dependents are retried by the next start_probe; the notification
        // itself is a no-op beyond satisfying the dependency check
        let _ = provider;
    }

    /// Teardown a device: exclusive claim, children-first cascade, and the
    /// freed cores recorded in order (`REQ_dd_lifecycle_001`).
    pub fn teardown(&mut self, device: DeviceId) -> Option<Vec<DriverId>> {
        let entry = &mut self.devices[device.0 as usize];
        if entry.tearing_down || entry.bound.is_none() {
            return None; // exclusive removal claim
        }
        entry.tearing_down = true;

        let mut freed = Vec::new();
        // children first: any device whose bound driver depends on this device
        let children: Vec<DeviceId> = (0..self.devices.len())
            .filter(|&i| {
                if i == device.0 as usize {
                    return false;
                }
                match self.devices[i].bound {
                    Some(driver) => self
                        .drivers
                        .iter()
                        .find(|(d, _)| d.id == driver)
                        .map(|(d, _)| d.depends_on.contains(&device))
                        .unwrap_or(false),
                    None => false,
                }
            })
            .map(|i| DeviceId(i as u32))
            .collect();
        for child in children {
            if let Some(mut child_freed) = self.teardown(child) {
                freed.append(&mut child_freed);
            }
        }

        let driver = self.devices[device.0 as usize].bound.take().unwrap();
        freed.push(driver);
        self.teardowns.push(driver);
        self.devices[device.0 as usize].tearing_down = false;
        Some(freed)
    }
}
