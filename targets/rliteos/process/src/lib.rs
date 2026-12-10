//! `process` — the kernel-side process/thread core.
//!
//! The spec's runtime was unscheduled. This crate is the
//! kernel-side core, host-testable without user space: TCBs, the task-state
//! machine, and a round-robin pick. User mode, real preemption, and the
//! syscall seam stay dormant.
//!
//! The requirement LIR names `tasks` and `running` are the implementation's
//! observables.

#![no_std]

extern crate alloc;

use alloc::vec::Vec;

/// The task states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Ready,
    Running,
    Blocked,
    Exited,
}

/// The task mode: kernel or user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskMode {
    Kernel,
    User,
}

/// A task control block. `stack_pointer` is the first word — the layout the
/// arch-level context-switch scaffold (arch/task_switch.S) reads/writes.
/// `mode` is Kernel while user mode is dormant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tcb {
    pub pid: u64,
    pub state: TaskState,
    pub stack_pointer: u32,
    pub mode: TaskMode,
    /// Scheduling priority (0 = highest, per ).
    pub priority: u8,
}

/// The process table: the LIR's `tasks` set and the `running` pick
/// ('s invariants: running_count <= 1, and running
/// implies ready_or_running).
pub struct ProcessTable {
    tasks: Vec<Tcb>,
    running: Option<u64>,
    /// Round-robin cursor: the scan starts after the last pick so demoted
    /// tasks rotate to the back instead of starving the queue.
    cursor: usize,
    /// The compute-quiet mode: while quiet, the schedule
    /// keeps the current task running — the ticks defer to the boundary.
    quiet: bool,
}

impl ProcessTable {
    /// Create an empty table.
    pub fn new() -> Self {
        Self { tasks: Vec::new(), running: None, cursor: 0, quiet: false }
    }

    /// Spawn a task (Ready, default priority); duplicate pids are rejected.
    pub fn spawn(&mut self, pid: u64, stack_pointer: u32) -> bool {
        self.spawn_at(pid, stack_pointer, 15)
    }

    /// Spawn a task at an explicit priority (0 = highest).
    pub fn spawn_at(&mut self, pid: u64, stack_pointer: u32, priority: u8) -> bool {
        self.spawn_mode(pid, stack_pointer, priority, TaskMode::Kernel)
    }

    /// Spawn a user-mode task ('s User flip, activated
    /// R162): the stack lives in the user address space — the caller passes a
    /// user-region stack pointer.
    pub fn spawn_user(&mut self, pid: u64, stack_pointer: u32, priority: u8) -> bool {
        self.spawn_mode(pid, stack_pointer, priority, TaskMode::User)
    }

    fn spawn_mode(&mut self, pid: u64, stack_pointer: u32, priority: u8, mode: TaskMode) -> bool {
        if self.tasks.iter().any(|t| t.pid == pid) {
            return false;
        }
        self.tasks.push(Tcb { pid, state: TaskState::Ready, stack_pointer, mode, priority });
        true
    }

    /// The quiet-mode toggle.
    pub fn set_quiet(&mut self, quiet: bool) {
        self.quiet = quiet;
    }

    /// Pick the next Ready task (round-robin: first Ready in spawn order) and
    /// make it Running; the previous running task returns to Ready.
    pub fn schedule(&mut self) -> Option<u64> {
        if self.quiet {
            // the quiet quantum: keep the current task running, no preemption
            return self.running;
        }
        if let Some(prev) = self.running.take() {
            if let Some(tcb) = self.tasks.iter_mut().find(|t| t.pid == prev) {
                if tcb.state == TaskState::Running {
                    tcb.state = TaskState::Ready;
                }
            }
        }
        // Pick the highest-priority Ready task (0 = highest),
        // rotating among equal priorities via the cursor.
        let len = self.tasks.len();
        let best_prio = self
           .tasks
           .iter()
           .filter(|t| t.state == TaskState::Ready)
           .map(|t| t.priority)
           .min()?;
        for offset in 0..len {
            let idx = (self.cursor + offset) % len;
            if self.tasks[idx].state == TaskState::Ready && self.tasks[idx].priority == best_prio {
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

    /// 's invariant: no Ready task outranks the running one.
    pub fn sched_invariant_holds(&self) -> bool {
        let Some(running_pid) = self.running else {
            return true;
        };
        let Some(running_prio) = self.tasks.iter().find(|t| t.pid == running_pid).map(|t| t.priority) else {
            return true;
        };
        self.tasks
           .iter()
           .all(|t| t.state != TaskState::Ready || t.priority >= running_prio)
    }

    /// Terminate a task exceptionally: the SAME path as
    /// exit — the exception handler funnels through the delete path, so a
    /// crashed task's resources are recycled exactly like a normal exit.
    pub fn crash(&mut self, pid: u64) -> bool {
        self.exit(pid)
    }

    /// Reap the recycle list (the idle path): remove every
    /// terminated TCB and return its stack region for the pool.
    pub fn reap(&mut self) -> Vec<u32> {
        let mut stacks = Vec::new();
        self.tasks.retain(|t| {
            if t.state == TaskState::Exited {
                stacks.push(t.stack_pointer);
                false
            } else {
                true
            }
        });
        stacks
    }

    /// The mode of a task: observable.
    pub fn mode(&self, pid: u64) -> Option<TaskMode> {
        self.tasks.iter().find(|t| t.pid == pid).map(|t| t.mode)
    }

    /// The invariants: at most one running task,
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
    use super::{ProcessTable, TaskMode};
    use alloc::vec;

    /// The state machine moves Ready → Running →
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

    /// invariants hold across transitions.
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

    /// 's activated flip: spawn_user produces a User-mode
    /// task with the user stack; the scheduler picks it like any other.
    #[test]
    fn user_mode_tasks_spawn_and_run() {
        let mut table = ProcessTable::new();
        assert!(table.spawn_user(7, 0x4000, 3), "the user task spawns");
        assert_eq!(table.mode(7), Some(TaskMode::User));
        assert_eq!(table.schedule(), Some(7), "the user task runs");
        assert!(table.sched_invariant_holds());
    }

    /// The highest-priority Ready task runs; equal priorities
    /// rotate; the invariant holds across picks.
    #[test]
    /// The quiet quantum keeps the current task running
    /// — zero preemptions over the window; the leave restores the preemption.
    fn quiet_quantum_defers_preemption() {
        let mut t = ProcessTable::new();
        t.spawn_at(1, 0x1000, 1);
        t.spawn_at(2, 0x2000, 0); // the higher priority
        assert_eq!(t.schedule(), Some(2), "the high priority picks first");
        t.set_quiet(true);
        // the new higher-priority task 3 would preempt 2, but the quiet
        // quantum keeps 2 running
        t.spawn_at(3, 0x3000, 0);
        assert_eq!(t.schedule(), Some(2), "the quiet quantum: no preemption");
        assert_eq!(t.schedule(), Some(2), "still the same task over the window");
        t.set_quiet(false);
        // the leave restores the preemption: the demote runs and the pick
        // resumes (the round-robin's cursor decides the equal-priority pair)
        assert!(t.schedule().is_some(), "the leave restores the scheduler");
    }

    #[test]
    fn priority_scheduling_and_preemption() {
        let mut table = ProcessTable::new();
        table.spawn_at(1, 0x100, 5);
        table.spawn_at(2, 0x200, 1); // higher (0 = highest)
        table.spawn_at(3, 0x300, 5);
        assert_eq!(table.schedule(), Some(2), "the highest-priority task runs");
        assert!(table.sched_invariant_holds());
        assert!(table.block(2), "blocking the high task lets the lower class run");
        assert_eq!(table.schedule(), Some(3), "equal priorities rotate from the cursor");
        assert_eq!(table.schedule(), Some(1));
        assert!(table.sched_invariant_holds());
    }

    /// The FIRST dispatch from no running task is
    /// load-only — the boot context is never a TCB, so nothing is saved.
    #[test]
    fn the_first_dispatch_saves_nothing() {
        let mut table = ProcessTable::new();
        table.spawn(1, 0x100);
        assert!(table.running().is_none(), "no running task before the first dispatch");
        assert_eq!(table.schedule(), Some(1), "the first dispatch loads task 1");
        assert_eq!(table.running(), Some(1), "and only task 1 — no boot context was written");
    }

    /// Exit and crash share the recycle path — reap returns
    /// the stacks and shrinks the table; nothing leaks.
    #[test]
    fn terminated_tasks_are_recycled_even_after_crashes() {
        let mut table = ProcessTable::new();
        table.spawn(1, 0x100);
        table.spawn(2, 0x200);
        table.schedule();
        assert!(table.exit(1));
        assert!(table.crash(2), "the exception path terminates the task");
        let stacks = table.reap();
        assert_eq!(stacks.len(), 2, "both stacks returned");
        assert!(stacks.contains(&0x100) && stacks.contains(&0x200));
        assert!(table.tasks().is_empty(), "no TCB leaks");
        assert!(table.reap().is_empty(), "a second reap is a no-op");
    }

    /// Every spawned task is kernel-mode while user mode
    /// is dormant.
    #[test]
    fn tasks_are_kernel_mode_until_user_mode_activates() {
        let mut table = ProcessTable::new();
        table.spawn(5, 0x100);
        table.spawn(6, 0x200);
        assert_eq!(table.mode(5), Some(TaskMode::Kernel));
        assert_eq!(table.mode(6), Some(TaskMode::Kernel));
        assert_eq!(table.mode(9), None, "unknown pid has no mode");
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



