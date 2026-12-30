//! Serial port, 0xC0070000. Read in the BootROM: set-up at 0x30C, output at 0x34A.
//! +0 data, +8 control, +0xC divisor (clock / baud rate), +0x10 flags: bit 5 = transmitter full.
//!
//! While bit 12 of +8 is 1, the port's output holds IOA7, a data line of the screen, at 1; with 0 the line is free at once
//! (seen: docs/hardware/soc/uart.md). GUESS: R_FUNPOS0 and R_FUNPOS1 are not looked at, nor the short times at 0 while
//! the port sends.
use crate::log::Model;

/// Bit 12 of the control register
const ON: u32 = 1 << 12;

#[derive(Default)]
pub struct Uart {
    ctrl: u32,
    /// All that was written to the data register, also with the port off: so programs can say something in a test
    pub out: Vec<u8>,
    pub echo: bool,
}

impl Uart {
    /// Whether the port's output is on IOA7, which is then at 1.
    pub fn holds_ioa7(&self) -> bool {
        self.ctrl & ON != 0
    }
    pub fn read(&self, o: u32, _old: u32) -> Option<(u32, Model)> {
        match o {
            8 => Some((self.ctrl, Model::Modelled)),
            // GUESS: all the other flags read 0 (nothing received)
            0x10 => Some((0, Model::Modelled)),
            _ => None,
        }
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0 => {}
            8 => {
                self.ctrl = v;
                return Model::Modelled;
            }
            _ => return Model::Unmodelled,
        }
        self.out.push(v as u8);
        if self.echo {
            use std::io::Write;
            let mut s = std::io::stdout();
            let _ = s.write_all(&[v as u8]);
            let _ = s.flush();
        }
        Model::Modelled
    }
}
