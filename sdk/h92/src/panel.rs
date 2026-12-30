//! The panel's own controller, an NV3030A, and that of the projector on the same bus: commands sent through the pins
//! (`camera/screen.md`).
use gpcv2247f::gpio::Output;
use gpcv2247f::peripherals::Pins;
use gpcv2247f::regs::gpio::R_IOA_O_DATA;
use gpcv2247f::regs::gpio::{R_IOA_ATT, R_IOA_DIR};
use gpcv2247f::time::{sleep, Micros};

/// What the stock firmware sends at start: command, its data, milliseconds to wait after.
const SET_UP: [(u8, &[u8], u8); 31] = [
    (0xfd, &[0x06, 0x08], 0),
    (0x61, &[0x07, 0x04], 0),
    (0x62, &[0x00, 0x44, 0x40], 0),
    (0x65, &[0x08, 0x10, 0x21], 0),
    (0x66, &[0x08, 0x10, 0x21], 0),
    (0x67, &[0x21, 0x40], 0),
    (0x68, &[0x9f, 0x30, 0x2a, 0x21], 0),
    (0xb1, &[0x0f, 0x02, 0x04], 0),
    (0xb4, &[0x01], 0),
    (0xb5, &[0x02, 0x02, 0x0a, 0x14], 0),
    (0xb6, &[0x44, 0x00, 0x9f, 0x00, 0x02], 0),
    (0xe6, &[0x00, 0xff], 0),
    (0xe7, &[0x01, 0x04, 0x03, 0x03, 0x00, 0x12], 0),
    (0xe8, &[0x00, 0x70, 0x00], 0),
    (0xec, &[0x52], 0),
    (0xdf, &[0x11], 0),
    (0xe0, &[0x04, 0x05, 0x0c, 0x0f, 0x0e, 0x10, 0x0c, 0x16], 0),
    (0xe3, &[0x16, 0x13, 0x10, 0x0d, 0x0e, 0x09, 0x04, 0x05], 0),
    (0xe1, &[0x37, 0x79], 0),
    (0xe4, &[0x7f, 0x37], 0),
    (0xe2, &[0x26, 0x1f, 0x23, 0x36, 0x38, 0x3f], 0),
    (0xe5, &[0x3f, 0x3a, 0x36, 0x20, 0x27, 0x26], 0),
    (0xf6, &[0x01, 0x30], 0),
    (0xf1, &[0x01, 0x01, 0x20], 0),
    (0xfd, &[0xfa, 0xfc], 0),
    (0x3a, &[0x55], 0),
    (0x35, &[0x00], 0),
    (0x36, &[0x00], 0),
    (0x11, &[], 200),
    (0x29, &[], 10),
    (0x2c, &[], 0),
];

const INVERT_OFF: u8 = 0x20;
const INVERT_ON: u8 = 0x21;
const MEMORY_WRITE: u8 = 0x2C;

/// The bus, while the display controller does not have it.
pub(crate) struct Bus {
    _read: Output,
    data_not_command: Output,
    select: Output,
    write: Output,
}

impl Bus {
    pub(crate) fn new(pins: &Pins) -> Bus {
        R_IOA_ATT.set(0xFF);
        R_IOA_DIR.set(0xFF);
        // SAFETY: the screen's pins, taken here only. All strobes are at rest at 1.
        let pin = |bit| unsafe { pins.output(gpcv2247f::gpio::number('B', bit), true) };
        Bus {
            select: pin(2),
            data_not_command: pin(1),
            write: pin(3),
            _read: pin(0),
        }
    }
    fn send(&mut self, byte: u8, data: bool) {
        self.select.set(false);
        self.data_not_command.set(data);
        R_IOA_O_DATA.modify(|v| v & !0xFF | byte as u32);
        self.write.set(false);
        self.write.set(true);
        self.select.set(true);
    }
    pub(crate) fn set_up(&mut self) {
        for (command, data, wait) in SET_UP {
            self.send(command, false);
            for b in data {
                self.send(*b, true);
            }
            sleep(Micros::from_millis(wait as u64));
        }
        // A panel that is set up already, as after the stock firmware, shows inverted colours after the table
        self.invert(false);
    }
    /// Between two pictures only. Any other command ends the writing of pictures, so that is started again.
    pub(crate) fn invert(&mut self, on: bool) {
        self.send(if on { INVERT_ON } else { INVERT_OFF }, false);
        self.send(MEMORY_WRITE, false);
    }
}
