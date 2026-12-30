//! The panel, an NV3030A, as far as the commands that it gets through the pins (docs/hardware/camera/screen.md). The
//! stock firmware sends them so at start: read, 0x770BC and 0x77118, table at 0xB1FB2. IOA0-7 data, IOB1 0 for a
//! command and 1 for its data, IOB2 low selects the panel, IOB3 write strobe: the byte counts when it rises. The pins
//! must be plain outputs (direction 1, attribute 1), and R_TFT2_CTRL 0, or the display controller has them (inferred).
//! The projector's panel takes the same commands (seen).
//!
//! The meanings are those of the MIPI standard and of the data sheet of the NV3030B, a near relative; 0x20 and 0x21 are
//! seen on the camera. GUESS: the state at power-on (asleep, off, not inverted, whole window, not 16 bits a pixel), and
//! that a panel asleep or off is black.
//!
//! The stock firmware's table sent again to a panel that has had it leaves the colours inverted, until 0x20 (seen). Which
//! of its commands does that is not known, so only the whole table does it here, known by its commands in their order,
//! whatever their data. GUESS: it is as good as new after 0x01, or a reset of the chip.
//!
//! Not modelled: the voltages and the gamma curves of the other commands, the time that a command takes (the stock
//! firmware waits 200 ms after 0x11 and 10 ms after 0x29), pixels sent through the pins.

/// The memory write: pictures are taken only after it, until another command (data sheet of the NV3030B)
const WRITE: u8 = 0x2c;
/// Columns 0 to 239 and rows 0 to 319, as the parameters of 0x2A and 0x2B
const WHOLE: [u8; 8] = [0, 0, 0, 239, 0, 0, 1, 63];
const SIXTEEN_BITS: u8 = 0x55;

/// The commands of the stock firmware's table (read, 0xB1FB2)
const TABLE: [u8; 31] = [
    0xfd, 0x61, 0x62, 0x65, 0x66, 0x67, 0x68, 0xb1, 0xb4, 0xb5, 0xb6, 0xe6, 0xe7, 0xe8, 0xec, 0xdf,
    0xe0, 0xe3, 0xe1, 0xe4, 0xe2, 0xe5, 0xf6, 0xf1, 0xfd, 0x3a, 0x35, 0x36, 0x11, 0x29, 0x2c,
];

/// Bits of port B
const DATA: u32 = 1 << 1;
const SELECT: u32 = 1 << 2;
const STROBE: u32 = 1 << 3;

/// The levels that the processor gives to the pins; those that it does not drive are pulled high (GUESS)
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Pins {
    /// `None` when not all the eight are driven
    pub data: Option<u8>,
    pub control: u32,
}

impl Pins {
    /// From the output, direction and attribute of ports A and B
    pub fn new(a: [u32; 3], b: [u32; 3]) -> Self {
        let whole = a[1] & a[2] & 0xff == 0xff;
        Pins {
            data: whole.then_some(a[0] as u8),
            control: b[0] | !(b[1] & b[2]),
        }
    }
}

pub struct Panel {
    pins: Pins,
    command: u8,
    /// How many bytes of data came after the command
    given: usize,
    window: [u8; 8],
    /// 0x36: the order in which the memory is filled
    order: u8,
    format: u8,
    asleep: bool,
    on: bool,
    inverted: bool,
    /// How many commands of `TABLE` have just come, and whether all of it came before
    in_table: usize,
    set_up: bool,
    /// What is shown may have changed, for the bus to collect
    pub changed: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Panel {
            pins: Pins {
                data: None,
                control: !0,
            },
            command: 0,
            given: 0,
            window: WHOLE,
            order: 0,
            format: 0,
            asleep: true,
            on: false,
            inverted: false,
            in_table: 0,
            set_up: false,
            changed: false,
        }
    }
}

impl Panel {
    /// The pins have changed. `free`: the display controller leaves them alone, and no picture is on its way.
    pub fn pins(&mut self, new: Pins, free: bool) {
        let old = std::mem::replace(&mut self.pins, new);
        let rises = !old.control & new.control & STROBE != 0;
        let selected = (old.control | new.control) & SELECT == 0;
        if let (true, true, true, Some(byte)) = (rises, selected, free, new.data) {
            if new.control & DATA == 0 {
                self.begin(byte);
            } else {
                self.parameter(byte);
            }
        }
    }
    fn begin(&mut self, command: u8) {
        (self.command, self.given) = (command, 0);
        self.changed = true;
        match command {
            0x01 => {
                *self = Panel {
                    pins: self.pins,
                    command,
                    changed: true,
                    ..Panel::default()
                }
            }
            0x10 => self.asleep = true,
            0x11 => self.asleep = false,
            0x20 => self.inverted = false,
            0x21 => self.inverted = true,
            0x28 => self.on = false,
            0x29 => self.on = true,
            _ => {}
        }
        self.in_table = if command == TABLE[self.in_table] {
            self.in_table + 1
        } else {
            (command == TABLE[0]) as usize
        };
        if self.in_table == TABLE.len() {
            self.inverted |= self.set_up;
            (self.in_table, self.set_up) = (0, true);
        }
    }
    fn parameter(&mut self, v: u8) {
        let n = self.given;
        self.given += 1;
        match (self.command, n) {
            (0x2a, 0..4) => self.window[n] = v,
            (0x2b, 0..4) => self.window[4 + n] = v,
            (0x36, 0) => self.order = v,
            (0x3a, 0) => self.format = v,
            _ => {}
        }
    }
    /// Why a picture from the display controller would not get into the panel's memory as it should, if so.
    pub fn trouble(&self) -> Option<&'static str> {
        [
            (
                self.command != WRITE,
                "the panel's last command is not 0x2C, the memory write",
            ),
            (
                self.given > 0,
                "pixels sent to the panel through the pins are not modelled",
            ),
            (
                self.format != SIXTEEN_BITS,
                "the panel is not set to 16 bits a pixel, 0x3A with 0x55",
            ),
            (
                self.window != WHOLE || self.order != 0,
                "a panel with a window (0x2A, 0x2B) or another order (0x36) is not modelled",
            ),
        ]
        .into_iter()
        .find_map(|(bad, why)| bad.then_some(why))
    }
    /// Whether it shows its memory, and with inverted colours; `None`: black.
    pub fn shows(&self) -> Option<bool> {
        (self.on && !self.asleep).then_some(self.inverted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(p: &mut Panel, data: bool, byte: u8, free: bool) {
        let level = |bits| Pins::new([byte as u32, 0xff, 0xff], [bits, 0xf, 0xf]);
        let d = if data { DATA } else { 0 };
        for bits in [d | STROBE, d, d | STROBE, d | STROBE | SELECT] {
            p.pins(level(bits), free);
        }
    }

    #[test]
    fn set_up_then_commands() {
        let mut p = Panel::default();
        assert!(p.trouble().is_some() && p.shows().is_none());
        for c in [0x11, 0x29, 0x3a] {
            send(&mut p, false, c, true);
        }
        send(&mut p, true, 0x55, true);
        assert!(p.trouble().unwrap().contains("0x2C"));
        send(&mut p, false, 0x2c, true);
        assert_eq!((p.trouble(), p.shows()), (None, Some(false)));
        // The controller has the pins
        send(&mut p, false, 0x21, false);
        assert_eq!((p.trouble(), p.shows()), (None, Some(false)));
        send(&mut p, false, 0x21, true);
        assert_eq!(p.shows(), Some(true));
        assert!(p.trouble().is_some());
        send(&mut p, false, 0x2c, true);
        assert_eq!(p.trouble(), None);
        for (c, shows) in [
            (0x28, None),
            (0x29, Some(true)),
            (0x10, None),
            (0x11, Some(true)),
            (0x01, None),
        ] {
            send(&mut p, false, c, true);
            assert_eq!(p.shows(), shows, "{c:#x}");
        }
    }

    #[test]
    fn table_sent_again() {
        let mut p = Panel::default();
        let table = |p: &mut Panel, commands: &[u8]| {
            for c in commands {
                send(p, false, *c, true);
                if *c == 0x3a {
                    send(p, true, 0x55, true);
                }
            }
        };
        table(&mut p, &TABLE);
        assert_eq!((p.trouble(), p.shows()), (None, Some(false)));
        // Not the whole table
        table(&mut p, &TABLE[1..]);
        assert_eq!(p.shows(), Some(false));
        for _ in 0..2 {
            table(&mut p, &TABLE);
            assert_eq!((p.trouble(), p.shows()), (None, Some(true)));
        }
        table(&mut p, &[0x20]);
        assert!(p.trouble().is_some());
        table(&mut p, &[0x2c]);
        assert_eq!((p.trouble(), p.shows()), (None, Some(false)));
        table(&mut p, &[0x01]);
        table(&mut p, &TABLE);
        assert_eq!(p.shows(), Some(false));
    }

    #[test]
    fn pins_that_are_no_outputs() {
        // One data line, then the strobe, is not driven
        for (data, control) in [(0x7f, 0xf), (0xff, 0x7)] {
            let mut p = Panel::default();
            for strobe in [STROBE, 0, STROBE] {
                p.pins(Pins::new([0x11, 0xff, data], [strobe, control, 0xf]), true);
            }
            assert!(p.asleep);
        }
    }
}
