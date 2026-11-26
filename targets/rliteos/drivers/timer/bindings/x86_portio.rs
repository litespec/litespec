//! Port-mapped timer binding (PIT-style: compare via port write, ack via port).

use hal_core::io::PortIoOp;

use crate::core::TimerDevice;

const COMPARE_PORT: u16 = 0x40;
const ACK_PORT: u16 = 0x20;

/// Compare/ack port access over any `PortIoOp` handle.
pub struct PortIoTimer<P: PortIoOp> {
    ports: P,
}

impl<P: PortIoOp> PortIoTimer<P> {
    /// Bind the device to a port-I/O provider.
    pub const fn new(ports: P) -> Self {
        Self { ports }
    }

    /// Reclaim the port handle.
    pub fn free(self) -> P {
        self.ports
    }
}

impl<P: PortIoOp> TimerDevice for PortIoTimer<P> {
    fn set_compare(&mut self, ticks: u64) {
        self.ports.outb(COMPARE_PORT, ticks as u8);
    }

    fn ack_irq(&mut self) {
        self.ports.outb(ACK_PORT, 1);
    }
}
