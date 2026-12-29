//! 0xD0800000: the image processor between the sensor and the scalers, and 0xD0F00000, the MIPI input before it. Only
//! the frames and their interrupts are modelled, not what the image processor does to the picture.
//!
//! Image processor (read in its interrupt handler, 0x50898; IRQ 0x2C):
//! +0x158 interrupt enable, +0x164 status, write 1 to clear: bit 4 counts frames (0x31EA0), bits 1, 2 and 7 say that
//!    measurements of the picture are ready (0x31FB4, 0x32084, 0x32384), bit 3 is an error (0x34840)
//! +0x680 enable and +0x67C status of a second group: bit 0 is counted too (0x34890)
//! +0x248 bit 0: the first group is pending, bit 1: the second
//!
//! MIPI input (read, 0x1CBE4 to 0x1CEE0): +0x00 bit 0 on, +0x14 height + 2 and width (1280x720).
//!
//! GUESS: the frame rate, and that all the interrupts of a frame come together at its end.
use crate::log::Model;

const FRAME: u32 = 1 << 4;
const MEASURED: u32 = 1 << 1 | 1 << 2 | 1 << 7;
/// GUESS: frames per second
const RATE: u64 = 30;

#[derive(Default)]
pub struct Cdsp {
    enable: [u32; 2],
    status: [u32; 2],
    mipi_on: bool,
    elapsed: u64,
    pub frames: u64,
}

impl Cdsp {
    /// Gives true at the end of a frame.
    pub fn advance(&mut self, cycles: u64, hz: u64) -> bool {
        if !self.mipi_on {
            return false;
        }
        self.elapsed += cycles;
        let end = self.elapsed >= hz / RATE;
        if end {
            self.elapsed = 0;
            self.frames += 1;
            self.status[0] |= FRAME | MEASURED;
            self.status[1] |= 1;
        }
        end
    }

    fn group(&self, i: usize) -> bool {
        self.status[i] & self.enable[i] != 0
    }

    pub fn read(&self, o: u32) -> Option<(u32, Model)> {
        let v = match o {
            0x158 => self.enable[0],
            0x164 => self.status[0],
            0x680 => self.enable[1],
            0x67c => self.status[1],
            0x248 => self.group(0) as u32 | (self.group(1) as u32) << 1,
            _ => return None,
        };
        Some((v, Model::Modelled))
    }

    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0x158 => self.enable[0] = v,
            0x164 => self.status[0] &= !v,
            0x680 => self.enable[1] = v,
            0x67c => self.status[1] &= !v,
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }

    pub fn mipi_write(&mut self, o: u32, v: u32) -> Model {
        if o != 0 {
            return Model::Unmodelled;
        }
        self.mipi_on = v & 1 != 0;
        Model::Modelled
    }

    pub fn pending(&self) -> bool {
        self.group(0) || self.group(1)
    }
}
