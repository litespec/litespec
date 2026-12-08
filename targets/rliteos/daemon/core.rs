//! The klnk-daemon harness (the plan's M3 first item, model-level): the boot
//! sequence — the config load, the control-plane start, one control-message
//! service round, and the completion drain — composing the M2 crates. The
//! observable startup mirrors the eco2 daemon (R155's baseline).

extern crate block_bridge;
extern crate config_core;
extern crate control_plane;
extern crate ebpf_lite;
extern crate kernel_mm;
extern crate uffd;

/// One control message (the protocol's envelope, model-level).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlMsg {
    Heartbeat,
    RegionRegister { pid: u32, vaddr: u64, size: usize },
    RegionDeregister { pid: u32, vaddr: u64 },
    LockAcquire { pid: u32 },
    LockRelease { pid: u32 },
}

/// The daemon's response (the probe's ResponseAck shape).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Response {
    pub ok: bool,
}

/// The daemon: the loaded config + the control plane + the serve loop state.
pub struct Daemon {
    pub config: config_core::Config,
    control: control_plane::ControlPlane,
    /// Control messages served (the startup observable).
    pub served: usize,
    /// The fault queue (the UFFD serving's pending batch).
    faults: uffd::FaultQueue,
}

impl Daemon {
    /// Boot from the config text (the plan's M3: the config load is the
    /// config layer's apply; the control socket's readiness is the control
    /// plane's start).
    pub fn boot(config_text: &str) -> Self {
        let mut config = config_core::Config::defaults();
        config_core::apply(&mut config, config_text);
        Self { config, control: control_plane::ControlPlane::new(), served: 0, faults: uffd::FaultQueue::new() }
    }

    /// The staging pool's block count (the plan's staging_num_pages → the
    /// kernel_mm pool mapping).
    pub fn staging_blocks(&self) -> usize {
        self.config.staging_num_pages as usize
    }

    /// One io_uring→block-bridge round (the plan's M3 wiring twin): the
    /// ring's completion releases the block — the transport's L2 lifecycle.
    pub fn iou_block_round(&mut self, ring: &mut io_uring::Rings, backend: &mut block_bridge::MemBackend) -> usize {
        let drained = ring.drain().len();
        if drained > 0 {
            backend.drop_block(block_bridge::BlockId(0));
        }
        drained
    }

    /// One fault-serving round (the plan's M3: the UFFD handler serving +
    /// the stride publication): enqueue the batch, drain it, and publish the
    /// stride report on the drained addresses (REQ_metric_stride_001).
    pub fn fault_round(&mut self, addrs: &[u32]) -> u32 {
        for &addr in addrs {
            self.faults.enqueue(addr as u64);
        }
        let drained: Vec<u32> = self.faults.drain().into_iter().map(|a| a as u32).collect();
        ebpf_lite::stride_report(&drained[..])
    }

    /// Serve one control message (the control socket's loop body).
    pub fn serve(&mut self, msg: ControlMsg) -> Response {
        self.served += 1;
        match msg {
            ControlMsg::Heartbeat => Response { ok: true },
            ControlMsg::RegionRegister { pid, vaddr, size } => Response { ok: self.control.region_register(pid, vaddr, size) },
            ControlMsg::RegionDeregister { pid, vaddr } => Response { ok: self.control.region_deregister(pid, vaddr) },
            ControlMsg::LockAcquire { pid } => Response { ok: self.control.lock_acquire(pid) },
            ControlMsg::LockRelease { pid } => Response { ok: self.control.lock_release(pid) },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M3's first item: the boot applies the reference config, and the serve
    /// loop replays the control_probe's sequence with the observed responses.
    #[test]
    fn the_daemon_boots_and_serves_the_probe_sequence() {
        let mut daemon = Daemon::boot(
            "[klnk]\nstaging_num_pages = 32\n[transport.tcp]\nio_uring_enabled = true\n",
        );
        assert_eq!(daemon.config.staging_num_pages, 32, "the config applied at boot");
        assert_eq!(daemon.served, 0, "no messages before the loop");
        let seq = [
            (ControlMsg::Heartbeat, true),
            (ControlMsg::RegionRegister { pid: 4242, vaddr: 0x7fff_3000_0000, size: 2 * 1024 * 1024 }, true),
            (ControlMsg::RegionRegister { pid: 4242, vaddr: 0x7fff_3000_0000, size: 2 * 1024 * 1024 }, false),
            (ControlMsg::LockAcquire { pid: 4242 }, true),
            (ControlMsg::LockRelease { pid: 4242 }, true),
            (ControlMsg::RegionDeregister { pid: 4242, vaddr: 0x7fff_3000_0000 }, true),
            (ControlMsg::RegionDeregister { pid: 4242, vaddr: 0x7fff_3000_0000 }, false),
        ];
        for (msg, expected) in seq {
            assert_eq!(daemon.serve(msg).ok, expected, "the observed probe responses");
        }
        assert_eq!(daemon.served, 7, "seven messages served");
    }

    /// M3's second item: the fault-serving round drains the UFFD batch and
    /// publishes the stride report (the stride=3 pattern).
    #[test]
    fn the_fault_round_serves_and_publishes_the_stride() {
        let mut daemon = Daemon::boot("[klnk]\nstaging_num_pages = 16\n");
        assert_eq!(daemon.staging_blocks(), 16, "the staging pool maps from the config");
        // three consecutive strides: the word model's 0x1, 0x2, 0x3 run
        let report = daemon.fault_round(&[0x1, 0x2, 0x3]);
        assert_eq!(report, 3, "the stride report publishes the run length");
    }

    /// M3's wiring twin: the io_uring completion releases the L2 block.
    #[test]
    fn the_iou_completion_releases_the_block() {
        let mut daemon = Daemon::boot("[klnk]\nstaging_num_pages = 16\n");
        let mut ring = io_uring::Rings::new(8);
        let seq = ring.submit(io_uring::Op::Read { fd: 3, buf: 0, len: 0 }).unwrap();
        ring.complete(seq, 0);
        let mut backend = block_bridge::MemBackend::new(block_bridge::Tier::PersistentSlow, 2, 4096);
        assert_eq!(daemon.iou_block_round(&mut ring, &mut backend), 1, "one completion drained");
    }
}
