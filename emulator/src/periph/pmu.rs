//! 0xC0050000: a window on the 8-bit registers of another block (power and clock-keeping, inferred from the BootROM
//! keeping a signature there and the firmware reading a 48-bit time at 0x30-0x35).
//! Read in the BootROM (0x2672 read, 0x26B8 write) and the firmware (0x13BF4, 0x13E34):
//! +4 number, +8 value to write, +0xC command (1 write, 2 read), +0x10 bit 0 = done, +0x14 value read.
use crate::log::Model;

pub struct Pmu {
    /// GUESS: all 0 at power-on. The BootROM takes 0 in registers 2, 4, 5 and 6 as a first power-on and fills them.
    pub regs: [u8; 256],
    index: u8,
    wdata: u8,
    rdata: u8,
}

impl Default for Pmu {
    fn default() -> Self {
        Pmu {
            regs: [0; 256],
            index: 0,
            wdata: 0,
            rdata: 0,
        }
    }
}

impl Pmu {
    pub fn read(&self, o: u32, _old: u32) -> Option<(u32, Model)> {
        match o {
            0x10 => Some((1, Model::Modelled)), // always done: no delay is modelled
            // The contents of the block behind are a plain memory here.
            0x14 => Some((self.rdata as u32, Model::Guess)),
            _ => None,
        }
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            4 => self.index = v as u8,
            8 => self.wdata = v as u8,
            0xc => {
                // The write routine keeps the old bits (it ORs 1), so a write can come with bit 1 still set.
                if v & 1 != 0 {
                    self.regs[self.index as usize] = self.wdata;
                } else if v & 2 != 0 {
                    self.rdata = self.regs[self.index as usize];
                }
            }
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }
}
