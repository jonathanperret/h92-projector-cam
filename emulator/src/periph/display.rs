//! 0xD0500000: the display controller, as far as the end of a picture, and the panel, an NV3030A (its name is in the
//! firmware's settings, 0xB219C). Read in the stock firmware: start at 0x15F4C, commands at 0x63FA8 and 0x63FE8,
//! interrupt
//! handler at 0x63E18, which gives the frame buffer back (0x77960).
//!
//! The stock firmware starts a picture on each edge of external line 0 (0x77890, set up at 0x77924): the panel's
//! tearing-effect output, once per refresh (inferred). Without it, it stops once its three frame buffers are full.
//!
//! +0x188 interrupt enable, +0x18C interrupt status (write 1 to clear), bit 19 a picture has been sent; IRQ 0x3B
//! +0x1E0 address of the picture
//! +0x2C0 bit 0 start, reads 0 again at once, long before the end (seen: docs/hardware/examples.md, square); bits 7-4 what is sent: 8 a command, 10 its data, 13 a picture
//!    (inferred, from the values written); +0x2EC the command or data
//! +0x380, +0x384 R_RANDOM0 and 1 (the maker's names for related chips): a new random number at each read (inferred: the
//!    games take their pieces, places and enemies from the first, 0x70F7C)
use crate::log::Model;

const SENT: u32 = 1 << 19;
const START: u32 = 1;
/// GUESS: refreshes of the panel per second
const REFRESH: u64 = 60;
/// A picture is sent in 16.04 ms at a CPU clock of 144 MHz (seen, the same example)
const SEND_US: u64 = 16_040;

#[derive(Default)]
pub struct Display {
    enable: u32,
    status: u32,
    ctrl: u32,
    /// Clock cycles since the picture on its way was started
    elapsed: Option<u64>,
    /// Clock cycles since the panel's last refresh
    refresh: u64,
    /// Clock cycles since power-on, and random numbers given
    clock: u64,
    given: u64,
}

impl Display {
    /// Gives true if the panel has begun a refresh.
    pub fn advance(&mut self, cycles: u64, hz: u64) -> bool {
        self.refresh += cycles;
        self.clock += cycles;
        let edge = self.refresh >= hz / REFRESH;
        if edge {
            self.refresh = 0;
        }
        if let Some(t) = &mut self.elapsed {
            *t += cycles;
            if *t >= hz * SEND_US / 1_000_000 {
                self.elapsed = None;
                self.status |= SENT;
            }
        }
        edge
    }
    /// GUESS: 15 bits, evenly spread. The stock firmware divides the number as a signed one (0x97434) and uses the
    /// remainder
    /// as a place in a table, so bit 31 cannot be set; it also takes the low 16 bits as signed (0x9454C). Here the
    /// number depends on the time and on how many came before, so the same run gives the same numbers.
    fn random(&mut self) -> u32 {
        self.given += 1;
        // The mixing steps of SplitMix64
        let mut v = (self.clock + self.given).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        v = (v ^ v >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        v = (v ^ v >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        (v >> 49) as u32
    }
    pub fn read(&mut self, o: u32) -> Option<(u32, Model)> {
        match o {
            0x188 => Some((self.enable, Model::Modelled)),
            0x18c => Some((self.status, Model::Modelled)),
            0x2c0 => Some((self.ctrl, Model::Modelled)),
            0x380 | 0x384 => Some((self.random(), Model::Guess)),
            _ => None,
        }
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0x188 => self.enable = v,
            0x18c => self.status &= !v,
            0x2c0 => {
                // Commands take no time, and a start during a picture is ignored: GUESS
                if v & START != 0 && v >> 4 & 15 == 13 && self.elapsed.is_none() {
                    self.elapsed = Some(0);
                }
                self.ctrl = v & !START;
            }
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }
    pub fn pending(&self) -> bool {
        self.status & self.enable != 0
    }
}
