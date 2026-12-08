//! The rliteos executor (REQ_exec_core_001 + REQ_exec_completion_001, M2):
//! the Tokio replacement — the runtime core IS the process crate's priority
//! scheduler, and the ready-sources ARE the UFFD batch drain and the io_uring
//! completion ring. Model-level: the executor composes the proven crates
//! without a new scheduler.

extern crate io_uring;
extern crate process;

use process::ProcessTable;

/// The executor: a priority scheduler over async tasks plus the two
/// completion ready-sources.
pub struct Executor {
    tasks: ProcessTable,
    next_pid: u64,
}

impl Executor {
    pub fn new() -> Self {
        Self { tasks: ProcessTable::new(), next_pid: 1 }
    }

    /// Spawn an async task onto the executor's scheduler (REQ_exec_core_001:
    /// the spawn IS the process crate's spawn — the executor adds nothing new).
    pub fn spawn(&mut self, stack: u32, priority: u8) -> u64 {
        let pid = self.next_pid;
        self.next_pid += 1;
        self.tasks.spawn_at(pid, stack, priority);
        pid
    }

    /// Wake a task from its block (the completion path's effect).
    pub fn wake(&mut self, pid: u64) -> bool {
        self.tasks.unblock(pid)
    }

    /// Run one scheduling step (the scheduler's pick).
    pub fn run_once(&mut self) -> Option<u64> {
        self.tasks.schedule()
    }

    /// Drain the UFFD batch and wake each faulted task (REQ_exec_completion_001:
    /// the completion driver IS the batch drain).
    pub fn drain_uffd(&mut self, batch: &[u64], pid_by_addr: impl Fn(u64) -> Option<u64>) -> usize {
        let mut woken = 0;
        for &addr in batch {
            if let Some(pid) = pid_by_addr(addr) {
                if self.wake(pid) {
                    woken += 1;
                }
            }
        }
        woken
    }

    /// Drain the io_uring ring and wake the completions' owners.
    pub fn drain_iou(&mut self, ring: &mut io_uring::Rings, pid_by_seq: impl Fn(u64) -> Option<u64>) -> usize {
        let mut woken = 0;
        for cqe in ring.drain() {
            if let Some(pid) = pid_by_seq(cqe.seqno) {
                if self.wake(pid) {
                    woken += 1;
                }
            }
        }
        woken
    }

    /// The executor's tasks (observability).
    pub fn tasks(&self) -> &ProcessTable {
        &self.tasks
    }

    /// Mutable access for the completion tests' block path.
    pub fn tasks_mut(&mut self) -> &mut ProcessTable {
        &mut self.tasks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// REQ_exec_core_001: the spawn IS the priority scheduler's spawn; the
    /// highest-priority task runs first.
    #[test]
    fn the_executor_core_is_the_priority_scheduler() {
        let mut ex = Executor::new();
        let low = ex.spawn(0x100, 5);
        let high = ex.spawn(0x200, 1);
        assert_eq!(ex.run_once(), Some(high), "the high-priority task runs");
        assert!(ex.tasks_mut().block(high), "blocking the high task lets the low run");
        assert_eq!(ex.run_once(), Some(low));
        assert!(ex.tasks().sched_invariant_holds());
    }

    /// REQ_exec_completion_001: the UFFD batch drain wakes the faulted tasks.
    #[test]
    fn the_uffd_batch_drains_into_wakeups() {
        let mut ex = Executor::new();
        let pid = ex.spawn(0x100, 1);
        ex.run_once();
        ex.tasks_mut().block(pid);
        let woken = ex.drain_uffd(&[0x4000], |addr| if addr == 0x4000 { Some(pid) } else { None });
        assert_eq!(woken, 1, "the faulted task wakes");
        assert_eq!(ex.run_once(), Some(pid), "and runs again");
    }

    /// The io_uring ring's completions wake their owners.
    #[test]
    fn the_iou_ring_drains_into_wakeups() {
        let mut ex = Executor::new();
        let pid = ex.spawn(0x100, 1);
        ex.run_once();
        ex.tasks_mut().block(pid);
        let mut ring = io_uring::Rings::new(8);
        let seq = ring.submit(io_uring::Op::Read { fd: 3, buf: 0, len: 0 }).unwrap();
        ring.complete(seq, 0);
        let woken = ex.drain_iou(&mut ring, |s| if s == seq { Some(pid) } else { None });
        assert_eq!(woken, 1);
    }
}
