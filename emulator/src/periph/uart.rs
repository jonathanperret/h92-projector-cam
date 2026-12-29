//! Serial port, 0xC0070000. Read in the BootROM: set-up at 0x30C, output at 0x34A.
//! +0 data, +8 control, +0xC divisor (clock / baud rate), +0x10 flags: bit 5 = transmitter full.
use crate::log::Model;

#[derive(Default)]
pub struct Uart {
    pub out: Vec<u8>,
    pub echo: bool,
}

impl Uart {
    pub fn read(&self, o: u32, _old: u32) -> Option<(u32, Model)> {
        // GUESS: all the other flags read 0 (nothing received)
        (o == 0x10).then_some((0, Model::Modelled))
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        if o != 0 {
            return Model::Unmodelled;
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
