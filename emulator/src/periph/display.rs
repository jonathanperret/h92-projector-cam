//! 0xD0500000: the display controller, as far as the end of a picture, and the panel, an NV3030A (its name is in the
//! firmware's settings, 0xB219C). Read in the firmware: start at 0x15F4C, commands at 0x63FA8 and 0x63FE8, interrupt
//! handler at 0x63E18, which gives the frame buffer back (0x77960).
//!
//! The firmware starts a picture on each edge of external line 0 (0x77890, set up at 0x77924): the panel's
//! tearing-effect output, once per refresh (inferred). Without it, it stops once its three frame buffers are full.
//!
//! +0x188 interrupt enable, +0x18C interrupt status (write 1 to clear), bit 19 a picture has been sent; IRQ 0x3B
//! +0x1E0 address of the picture
//! +0x2C0 bit 0 start, reads 1 while busy; bits 7-4 what is sent: 8 a command, 10 its data, 13 a picture
//!    (inferred, from the values written); +0x2EC the command or data
use crate::log::Model;

const SENT: u32 = 1 << 19;
const BUSY: u32 = 1;
/// GUESS: refreshes of the panel per second
const REFRESH: u64 = 60;
/// GUESS: a picture takes this part of a second to send
const SEND: u64 = 100;

#[derive(Default)]
pub struct Display {
    enable: u32,
    status: u32,
    ctrl: u32,
    /// Clock cycles since the picture was started
    elapsed: u64,
    /// Clock cycles since the panel's last refresh
    refresh: u64,
}

impl Display {
    /// Gives true if the panel has begun a refresh.
    pub fn advance(&mut self, cycles: u64, hz: u64) -> bool {
        self.refresh += cycles;
        let edge = self.refresh >= hz / REFRESH;
        if edge {
            self.refresh = 0;
        }
        if self.ctrl & BUSY == 0 {
            return edge;
        }
        self.elapsed += cycles;
        if self.elapsed >= hz / SEND {
            self.ctrl &= !BUSY;
            self.status |= SENT;
        }
        edge
    }
    pub fn read(&self, o: u32) -> Option<(u32, Model)> {
        match o {
            0x188 => Some((self.enable, Model::Modelled)),
            0x18c => Some((self.status, Model::Modelled)),
            0x2c0 => Some((self.ctrl, Model::Modelled)),
            _ => None,
        }
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0x188 => self.enable = v,
            0x18c => self.status &= !v,
            0x2c0 => {
                if v & !self.ctrl & BUSY != 0 {
                    self.elapsed = 0;
                }
                self.ctrl = v;
                if v >> 4 & 15 != 13 {
                    self.ctrl &= !BUSY; // commands take no time
                }
            }
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }
    pub fn pending(&self) -> bool {
        self.status & self.enable != 0
    }
}
