//! `process` — the kernel-side process/thread core (requirements/process_thread.yaml).
//!
//! The spec's runtime was unscheduled (REQ_pt_status_001). This crate is the
//! kernel-side core, host-testable without user space: TCBs, the task-state
//! machine, and a round-robin pick. User mode, real preemption, and the
//! syscall seam stay dormant (REQ_pt_process_001, REQ_pt_revisit_001).
//!
//! The requirement LIR names `tasks` and `running` are the implementation's
//! observables.

#![no_std]

extern crate alloc;

use alloc::vec::Vec;

/// The task states (REQ_pt_thread_model_001).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Ready,
    Running,
    Blocked,
    Exited,
}

/// A task control block. `stack_pointer` is the first word — the layout the
/// arch-level context-switch scaffold (arch/task_switch.S) reads/writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tcb {
    pub pid: u64,
    pub state: TaskState,
    pub stack_pointer: u32,
}

/// The process table: the LIR's `tasks` set and the `running` pick
/// (REQ_pt_thread_model_001's invariants: running_count <= 1, and running
/// implies ready_or_running).
pub struct ProcessTable {
    tasks: Vec<Tcb>,
    running: Option<u64>,
    /// Round-robin cursor: the scan starts after the last pick so demoted
    /// tasks rotate to the back instead of starving the queue.
    cursor: usize,
}

impl ProcessTable {
    /// Create an empty table.
    pub fn new() -> Self {
        Self { tasks: Vec::new(), running: None, cursor: 0 }
    }

    /// Spawn a task (Ready); duplicate pids are rejected.
    pub fn spawn(&mut self, pid: u64, stack_pointer: u32) -> bool {
        if self.tasks.iter().any(|t| t.pid == pid) {
            return false;
        }
        self.tasks.push(Tcb { pid, state: TaskState::Ready, stack_pointer });
        true
    }

    /// Pick the next Ready task (round-robin: first Ready in spawn order) and
    /// make it Running; the previous running task returns to Ready.
    pub fn schedule(&mut self) -> Option<u64> {
        if let Some(prev) = self.running.take() {
            if let Some(tcb) = self.tasks.iter_mut().find(|t| t.pid == prev) {
                if tcb.state == TaskState::Running {
                    tcb.state = TaskState::Ready;
                }
            }
        }
        let len = self.tasks.len();
        for offset in 0..len {
            let idx = (self.cursor + offset) % len;
            if self.tasks[idx].state == TaskState::Ready {
                self.tasks[idx].state = TaskState::Running;
                self.running = Some(self.tasks[idx].pid);
                self.cursor = (idx + 1) % len;
                return self.running;
            }
        }
        None
    }

    /// Block the running task; the running slot becomes free.
    pub fn block(&mut self, pid: u64) -> bool {
        let Some(tcb) = self.tasks.iter_mut().find(|t| t.pid == pid) else {
            return false;
        };
        if tcb.state != TaskState::Running {
            return false;
        }
        tcb.state = TaskState::Blocked;
        if self.running == Some(pid) {
            self.running = None;
        }
        true
    }

    /// Unblock a Blocked task back to Ready.
    pub fn unblock(&mut self, pid: u64) -> bool {
        let Some(tcb) = self.tasks.iter_mut().find(|t| t.pid == pid) else {
            return false;
        };
        if tcb.state != TaskState::Blocked {
            return false;
        }
        tcb.state = TaskState::Ready;
        true
    }

    /// Exit a task (Running or Ready); the slot frees.
    pub fn exit(&mut self, pid: u64) -> bool {
        let Some(tcb) = self.tasks.iter_mut().find(|t| t.pid == pid) else {
            return false;
        };
        tcb.state = TaskState::Exited;
        if self.running == Some(pid) {
            self.running = None;
        }
        true
    }

    /// The LIR's `tasks` observable (pids in the table).
    pub fn tasks(&self) -> Vec<u64> {
        self.tasks.iter().map(|t| t.pid).collect()
    }

    /// The LIR's `running` observable.
    pub fn running(&self) -> Option<u64> {
        self.running
    }

    /// The invariants (REQ_pt_thread_model_001): at most one running task,
    /// and a running task is never in a non-ready state.
    pub fn invariants_hold(&self) -> bool {
        let running_count = self.tasks.iter().filter(|t| t.state == TaskState::Running).count();
        running_count <= 1
            && self.tasks.iter().all(|t| {
                !(t.state == TaskState::Blocked || t.state == TaskState::Exited)
                    || self.running != Some(t.pid)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::ProcessTable;
    use alloc::vec;

    /// REQ_pt_thread_model_001: the state machine moves Ready → Running →
    /// Blocked → Ready → Exited with legal transitions only.
    #[test]
    fn state_machine_transitions() {
        let mut table = ProcessTable::new();
        assert!(table.spawn(1, 0x100));
        assert!(table.spawn(2, 0x200));
        assert_eq!(table.schedule(), Some(1));
        assert_eq!(table.running(), Some(1));
        assert!(table.block(1));
        assert!(!table.block(1), "blocking a non-running task is rejected");
        assert!(table.unblock(1));
        assert_eq!(table.schedule(), Some(2), "the rotation continues past the unblocked task's slot");
        assert_eq!(table.schedule(), Some(1), "the unblocked task re-enters the rotation");
        assert!(table.exit(1));
        assert_eq!(table.schedule(), Some(2), "the exited task leaves the rotation");
        assert!(table.invariants_hold());
    }

    /// Round-robin order follows spawn order.
    #[test]
    fn round_robin_order() {
        let mut table = ProcessTable::new();
        for pid in [3, 1, 2] {
            assert!(table.spawn(pid, 0x10));
        }
        assert_eq!(table.schedule(), Some(3));
        assert_eq!(table.schedule(), Some(1));
        assert_eq!(table.schedule(), Some(2));
        assert_eq!(table.schedule(), Some(3), "rotation wraps");
    }

    /// Duplicate pids are rejected.
    #[test]
    fn duplicate_pid_rejected() {
        let mut table = ProcessTable::new();
        assert!(table.spawn(7, 0x100));
        assert!(!table.spawn(7, 0x200));
        assert_eq!(table.tasks(), vec![7]);
    }

    /// REQ_pt_thread_model_001 invariants hold across transitions.
    #[test]
    fn invariants_hold_across_transitions() {
        let mut table = ProcessTable::new();
        table.spawn(1, 0x100);
        table.spawn(2, 0x200);
        assert!(table.invariants_hold());
        table.schedule();
        assert!(table.invariants_hold(), "running_count <= 1 after schedule");
        table.block(1);
        assert!(table.invariants_hold(), "no running task after block");
    }

    /// The state names exist and are observable (LIR traceability).
    #[test]
    fn observables_named_after_the_lir() {
        let mut table = ProcessTable::new();
        table.spawn(9, 0x100);
        assert_eq!(table.tasks(), vec![9]);
        table.schedule();
        assert_eq!(table.running(), Some(9));
        assert!(table.tasks().contains(&9));
    }
}
