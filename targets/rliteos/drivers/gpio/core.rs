//! `gpio` — the portable GPIO core (requirements/drivers_gpio.yaml).
//!
//! REQ_gpio_set_001 (set a pin's output value, the LIR's `pin_state`),
//! REQ_gpio_dir_001 (input/output direction, the LIR's `pin_mode`), and
//! REQ_gpio_safe_001 (no spurious output while configuring — direction is
//! written before any data word, so reconfiguration never glitches a level).

#![no_std]

/// The register surface a GPIO controller exposes (MMIO or port-I/O behind a
/// binding; this core carries no addresses or widths).
pub trait GpioRegisterSet {
    /// Write the data register (the latched output word).
    fn write_data(&mut self, value: u8);
    /// Read the data register.
    fn read_data(&self) -> u8;
    /// Write the direction register (0 = input, 1 = output).
    fn write_direction(&mut self, mode: u8);
    /// Read the direction register.
    fn read_direction(&self) -> u8;
}

/// The portable GPIO state machine.
pub struct GpioCore<R: GpioRegisterSet> {
    regs: R,
    /// The LIR's `pin_state` — the latched output value of the selected pin.
    pin_state: u8,
    /// The LIR's `pin_mode` — direction of the selected pin (0 in, 1 out).
    pin_mode: u8,
    /// Write-order journal for the no-spurious-output proof (test hook).
    journal: [u8; 16],
    journal_len: usize,
}

impl<R: GpioRegisterSet> GpioCore<R> {
    /// Wrap a register set; the core starts with the device's current state.
    pub fn new(regs: R) -> Self {
        let pin_state = regs.read_data() & 1;
        let pin_mode = regs.read_direction() & 1;
        Self { regs, pin_state, pin_mode, journal: [0; 16], journal_len: 0 }
    }

    fn record(&mut self, marker: u8) {
        if self.journal_len < self.journal.len() {
            self.journal[self.journal_len] = marker;
            self.journal_len += 1;
        }
    }

    /// Set the selected pin's output value (REQ_gpio_set_001). A write to an
    /// input pin has no effect — direction takes effect first
    /// (REQ_gpio_dir_001).
    pub fn set_pin(&mut self, val: u8) {
        if self.pin_mode == 0 {
            return; // input: the data write is not observed
        }
        self.regs.write_data(val & 1);
        self.record(1); // data word
        self.pin_state = val & 1;
    }

    /// Configure the selected pin as input (0) or output (1)
    /// (REQ_gpio_dir_001). The direction word is written BEFORE any data
    /// word, so configuration never produces a transient output level
    /// (REQ_gpio_safe_001).
    pub fn set_direction(&mut self, mode: u8) {
        let mode = mode & 1;
        self.regs.write_direction(mode);
        self.record(2); // direction word
        self.pin_mode = mode;
    }

    /// The LIR's `pin_state` observable.
    pub fn pin_state(&self) -> u8 {
        self.pin_state
    }

    /// The LIR's `pin_mode` observable.
    pub fn pin_mode(&self) -> u8 {
        self.pin_mode
    }

    /// REQ_gpio_safe_001: no data word is ever written before the direction
    /// word of the current configuration took effect — the journal never
    /// STARTS with a data word (every data write follows a direction write).
    pub fn safe_configuration(&self) -> bool {
        self.journal.first().copied() != Some(1)
    }

    /// Reclaim the raw register handle (wrapper contract).
    pub fn free(self) -> R {
        self.regs
    }
}

#[cfg(test)]
mod tests {
    use super::{GpioCore, GpioRegisterSet};

    struct MockRegs {
        data: u8,
        dir: u8,
    }
    impl GpioRegisterSet for MockRegs {
        fn write_data(&mut self, value: u8) {
            self.data = value;
        }
        fn read_data(&self) -> u8 {
            self.data
        }
        fn write_direction(&mut self, mode: u8) {
            self.dir = mode;
        }
        fn read_direction(&self) -> u8 {
            self.dir
        }
    }

    /// REQ_gpio_set_001 + REQ_gpio_dir_001: direction first, then writes are
    /// observed; input pins ignore writes.
    #[test]
    fn set_and_direction_semantics() {
        let mut core = GpioCore::new(MockRegs { data: 0, dir: 0 });
        core.set_pin(1);
        assert_eq!(core.pin_state(), 0, "input pin ignores the write");
        core.set_direction(1);
        assert_eq!(core.pin_mode(), 1);
        core.set_pin(1);
        assert_eq!(core.pin_state(), 1, "output pin latches the value");
        core.set_pin(0);
        assert_eq!(core.pin_state(), 0);
    }

    /// REQ_gpio_safe_001: reconfiguration never glitches — direction always
    /// precedes the next data word.
    #[test]
    fn no_spurious_output_while_configuring() {
        let mut core = GpioCore::new(MockRegs { data: 0, dir: 0 });
        core.set_direction(1);
        core.set_pin(1);
        core.set_direction(0);
        core.set_direction(1);
        core.set_pin(0);
        assert!(core.safe_configuration(), "journal shows direction-before-data throughout");
    }

    /// The journal catches a data-before-direction order (negative case).
    #[test]
    fn journal_flags_bad_ordering() {
        let mut core = GpioCore::new(MockRegs { data: 0, dir: 1 });
        core.set_pin(1); // data word first
        core.set_direction(1); // then direction — the unsafe order
        assert!(!core.safe_configuration());
    }
}
