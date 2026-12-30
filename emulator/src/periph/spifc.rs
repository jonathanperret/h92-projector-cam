//! 0xC0010000: the flash controller, behind the window at 0xB0000000 and for commands. Read in the stock firmware, in
//! the
//! one routine that drives it (0x152F8, and the wait at 0x15DAC):
//!
//! +0x00 control. Bit 0 ready, 10 the bytes to write come from memory (+0x30), not from +0x14, 13 write done,
//! 14 nothing to read yet, 15 done (write 1 to clear)
//! +0x04 bits 7-0 command byte, bit 9 command alone. Writing it starts the transaction
//! +0x08 bit 12 no address, 13 no data, 14 no byte after the address (on 4 wires); 11-8 dummy clocks
//! +0x0C, +0x10 address, low and high halves; +0x14 data to write (one byte); +0x18 data read (32 bits)
//! +0x1C, +0x20 how many bytes to write and to read; +0x30 where in memory the bytes to write are
//! +0x2C bit 0 on (set by the BootROM for this controller, cleared when it tries SPI0 on the same pins)
//!
//! Transactions take no time.
use super::flash::Flash;
use crate::log::Model;
use std::collections::VecDeque;

#[derive(Default)]
pub struct Spifc {
    r: [u32; 16],
    rx: VecDeque<u8>,
    /// Bytes waiting to be fetched from memory for a write: (address, length)
    pub write_from: Option<(u32, usize)>,
    /// Bytes still to come through +0x14. The stock firmware has code for it (0x154F0) but no use of
    /// it was found; ours works on the camera (seen).
    pub to_come: usize,
}

impl Spifc {
    pub fn read(&mut self, o: u32, _old: u32) -> Option<(u32, Model)> {
        let v = match o {
            0 => {
                let st = 1 | 1 << 13 | 1 << 15 | if self.rx.is_empty() { 1 << 14 } else { 0 };
                self.r[0] & !0xe001 | st
            }
            0x18 => (0..4).fold(0, |v, i| {
                v | (self.rx.pop_front().unwrap_or(0) as u32) << (8 * i)
            }),
            _ if o < 0x40 => self.r[o as usize / 4],
            _ => return None,
        };
        Some((v, Model::Modelled))
    }
    pub fn write(&mut self, f: &mut Flash, o: u32, v: u32) -> Model {
        if o >= 0x40 {
            return Model::Unmodelled;
        }
        if o != 0x18 {
            self.r[o as usize / 4] = v;
        }
        match o {
            0x14 => {
                if self.to_come > 0 {
                    f.transfer(v as u8);
                    self.to_come -= 1;
                    f.select(self.to_come > 0);
                }
                Model::Modelled
            }
            4 => {
                self.run(f);
                Model::Modelled
            }
            0 | 8 | 0xc | 0x10 | 0x18 | 0x1c | 0x20 | 0x30 => Model::Modelled,
            _ => Model::Unmodelled,
        }
    }
    fn begin(&self, f: &mut Flash) -> (bool, bool) {
        // Bits of their own, for the stock firmware leaves bit 14 as it was when it sets the other two (0x153DC)
        let alone = self.r[1] & 1 << 9 != 0;
        let addr = !alone && self.r[2] & 1 << 12 == 0;
        let data = !alone && self.r[2] & 1 << 13 == 0;
        f.select(false);
        f.select(true);
        f.transfer(self.r[1] as u8);
        if addr {
            let a = self.r[4] << 16 | self.r[3] & 0xffff;
            for s in [16, 8, 0] {
                f.transfer((a >> s) as u8);
            }
        }
        (addr, data)
    }
    fn run(&mut self, f: &mut Flash) {
        self.rx.clear();
        self.to_come = 0;
        if self.r[1] & 0xff == 0 {
            // Not a flash command: after each transaction the stock firmware puts the registers back as they were
            // (read), and here they were 0. On the camera they hold the set-up of the 0xB0000000 window.
            return;
        }
        if self.r[0] & 1 << 10 != 0 {
            // The bytes come from memory: the bus does the rest with finish_write()
            self.write_from = Some((self.r[12], self.r[7] as usize & 0xffff));
            return;
        }
        let (_, data) = self.begin(f);
        if data && self.r[7] & 0xffff != 0 {
            self.to_come = self.r[7] as usize & 0xffff;
            return;
        }
        if data {
            // Dummy bytes: as many as the command wants, whatever the controller was told (+8 bits 11-0)
            let d = match self.r[1] & 0xff {
                0x0b | 0x3b | 0x6b | 0xbb => 1,
                0xeb => 3,
                _ => 0,
            };
            for _ in 0..d {
                f.transfer(0);
            }
            for _ in 0..self.r[8] & 0xffff {
                self.rx.push_back(f.transfer(0));
            }
        }
        f.select(false);
    }
    pub fn finish_write(&mut self, f: &mut Flash, data: &[u8]) {
        if self.begin(f).1 {
            for b in data {
                f.transfer(*b);
            }
        }
        f.select(false);
    }
}
