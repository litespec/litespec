//! Port-mapped interrupt-controller binding (8259A-style: enable/disable via
//! OCW ports, EOI port 0x20, pending poll via status port).

use hal_core::io::PortIoOp;

use crate::core::IntcDevice;

const OCW_ENABLE: u16 = 0x21;
const OCW_DISABLE: u16 = 0x21;
const EOI: u16 = 0x20;
const STATUS: u16 = 0x20;

/// Controller port access over any `PortIoOp` handle.
pub struct PortIoIntc<P: PortIoOp> {
    ports: P,
}

impl<P: PortIoOp> PortIoIntc<P> {
    /// Bind the device to a port-I/O provider.
    pub const fn new(ports: P) -> Self {
        Self { ports }
    }

    /// Reclaim the port handle.
    pub fn free(self) -> P {
        self.ports
    }
}

impl<P: PortIoOp> IntcDevice for PortIoIntc<P> {
    fn enable_line(&mut self, irq: u32) {
        self.ports.outb(OCW_ENABLE, irq as u8);
    }

    fn disable_line(&mut self, irq: u32) {
        self.ports.outb(OCW_DISABLE, irq as u8 | 0x80);
    }

    fn ack(&mut self, _irq: u32) {
        self.ports.outb(EOI, 0x20);
    }

    fn pending_mask(&self) -> u64 {
        self.ports.inb(STATUS) as u64
    }
}
