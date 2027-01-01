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
    /// Whether it goes to standard output too
    pub echo: bool,
    /// Whether each line there begins with the time
    pub times: bool,
    /// A line has begun there, and not ended
    in_line: bool,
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
    /// After a restart the text goes on where it was.
    pub fn keep_output(&mut self, old: &Uart) {
        (self.echo, self.times, self.in_line) = (old.echo, old.times, old.in_line);
    }
    /// What standard output gets for a byte. The time is that of a line's first byte; nothing is held back, so a line
    /// that never ends is seen too.
    fn shown(&mut self, byte: u8, seconds: f64) -> Vec<u8> {
        let mut text = vec![];
        if self.times && !self.in_line {
            text = format!("[{seconds:9.4}] ").into_bytes();
        }
        self.in_line = byte != b'\n';
        text.push(byte);
        text
    }
    /// `seconds`: the time since the camera started
    pub fn write(&mut self, o: u32, v: u32, seconds: f64) -> Model {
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
            let _ = s.write_all(&self.shown(v as u8, seconds));
            let _ = s.flush();
        }
        Model::Modelled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(u: &mut Uart, text: &str, seconds: f64) -> String {
        let bytes = text.bytes().flat_map(|b| u.shown(b, seconds)).collect();
        String::from_utf8(bytes).unwrap()
    }
    #[test]
    fn each_line_has_the_time_of_its_start() {
        let mut u = Uart {
            times: true,
            ..Default::default()
        };
        assert_eq!(shown(&mut u, "a", 0.5), "[   0.5000] a");
        assert_eq!(shown(&mut u, "b\r\n\n", 12.0), "b\r\n[  12.0000] \n");
        // A restart in the middle of a line
        shown(&mut u, "c", 13.0);
        let mut new = Uart::default();
        new.keep_output(&u);
        assert_eq!(shown(&mut new, "d\ne", 0.0), "d\n[   0.0000] e");
        new.times = false;
        assert_eq!(shown(&mut new, "\nf\n", 1.0), "\nf\n");
    }
}
