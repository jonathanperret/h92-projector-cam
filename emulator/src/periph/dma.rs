//! DMA controller, 0xD0300000, 4 channels 0x40 apart. Read in the BootROM (0x2610, 0x29AA) and the stock firmware
//! (0x19A40
//! to 0x1AA80).
//! +0 control: bit 0 start, bit 9 reset, bits 13-12 unit (0 byte, 1 halfword, 2 word), bit 14 paced by a peripheral,
//!    bit 11 that peripheral is the source, bit 10 the destination
//! +4 source, +8 destination, +0xC count in units
//! +0x1F4 request number, 4 bits per channel; +0x1F8 bits 11-8 its fifth bit
//! +0x1FC bit n = channel n done, bit n+4 = failed (write 1 to clear). IRQ 0x38.
//!
//! Transfers are done at once.
use crate::log::Model;

/// One side of a transfer: memory at an address, or a peripheral.
#[derive(Clone, Copy, Debug)]
pub enum End {
    Memory(u32),
    Spi0,
    Sdc,
    /// Sound output, on this DMA channel
    Dac(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Dma {
    pub src: End,
    pub dst: End,
    pub len: usize,
}

pub enum Start {
    Memory(Dma),
    Peripheral(u32, Dma),
}

#[derive(Default, Clone, Copy)]
struct Channel {
    ctrl: u32,
    src: u32,
    dst: u32,
    count: u32,
    active: bool,
}

#[derive(Default)]
pub struct DmaCtl {
    ch: [Channel; 4],
    status: u32,
    request: u32,
    request_hi: u32,
}

impl DmaCtl {
    pub fn read(&self, o: u32, _old: u32) -> Option<(u32, Model)> {
        let v = match o {
            0x1fc => self.status,
            _ if o < 0x100 => {
                let c = &self.ch[o as usize / 0x40];
                match o & 0x3f {
                    0 => c.ctrl,
                    4 => c.src,
                    8 => c.dst,
                    0xc => c.count,
                    _ => return None,
                }
            }
            _ => return None,
        };
        Some((v, Model::Modelled))
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0x1fc => {
                self.status &= !v;
                // clearing "done" clears "failed" too: the code never clears the latter by itself (read)
                self.status &= !((v & 15) << 4);
            }
            0x1f4 => self.request = v,
            0x1f8 => {
                self.request_hi = v;
                return Model::Modelled;
            }
            _ if o < 0x100 => {
                let c = &mut self.ch[o as usize / 0x40];
                match o & 0x3f {
                    0 => {
                        c.ctrl = v;
                        if v & 1 << 9 != 0 {
                            *c = Channel::default();
                        }
                        c.active = v & 1 != 0;
                    }
                    4 => c.src = v,
                    8 => c.dst = v,
                    0xc => {
                        c.count = v;
                        // GUESS: a double-buffered channel, left enabled by the interrupt handler (0x19E2C), goes on
                        // with the next buffer when it is given its length, which comes after the two addresses
                        // (read, 0x1AECC to 0x1AEEC)
                        c.active |= c.ctrl & 1 != 0;
                    }
                    _ => return Model::Unmodelled,
                }
            }
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }
    pub fn ready(&self, n: usize) -> Option<Start> {
        let c = &self.ch[n];
        if !c.active {
            return None;
        }
        let len = (c.count << (c.ctrl >> 12 & 3)) as usize & 0xff_ffff;
        let d = Dma {
            src: End::Memory(c.src),
            dst: End::Memory(c.dst),
            len,
        };
        if c.ctrl & 1 << 14 == 0 {
            return Some(Start::Memory(d));
        }
        Some(Start::Peripheral(
            self.request >> (4 * n) & 15 | (self.request_hi >> (8 + n) & 1) << 4,
            d,
        ))
    }
    /// Channel `n` has begun a transfer that takes time: `done` will end it.
    pub fn begin(&mut self, n: usize) {
        self.ch[n].active = false;
    }
    pub fn running(&self, n: usize) -> bool {
        self.ch[n].ctrl & 1 != 0
    }
    /// The buffer of a double-buffered channel is over; the channel stays enabled.
    pub fn buffer_done(&mut self, n: usize) {
        self.status |= 1 << n;
    }
    pub fn done(&mut self, n: usize) {
        self.ch[n].active = false;
        self.ch[n].ctrl &= !1;
        self.status |= 1 << n;
    }
    pub fn pending(&self) -> bool {
        self.status & 15 != 0
    }
}
