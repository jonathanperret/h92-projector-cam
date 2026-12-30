//! DMA controller, 0xD0300000, 4 channels 0x40 apart. Read in the BootROM (0x2610, 0x29AA) and the stock firmware
//! (0x19A40
//! to 0x1AA80).
//! +0 control: bit 0 start, bit 9 reset, bits 13-12 unit (0 byte, 1 halfword, 2 word), bit 14 paced by a peripheral,
//!    bit 11 that peripheral is the source, bit 10 the destination
//! +4 source, +8 destination, +0xC count in units
//! +0x1F4 request number, 4 bits per channel; +0x1F8 bits 11-8 its fifth bit
//! +0x1FC bit n = channel n done, bit n+4 = failed (write 1 to clear). IRQ 0x38.
//!
//! Transfers are done at once. After one with the card the channel stays on, with its count at 0, until the control is
//! written again (seen on the camera).
use crate::log::Model;

const RESET: u32 = 1 << 9;
const FROM_PERIPHERAL: u32 = 1 << 11;
const SDC_DATA_OUT: u32 = 0xC026_0000;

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
    /// Its count was written while it was still on from a read of the card, for a write to it
    stray: bool,
    /// The control of its last start, until it is reset or stopped. Whether the camera leaves a channel on after a copy
    /// or SPI0 is not known: for `DmaCtl::mistake` it is taken as on.
    last: Option<u32>,
    /// A count was written since then
    counted: bool,
}

#[derive(Default)]
pub struct DmaCtl {
    ch: [Channel; 4],
    status: u32,
    request: u32,
    request_hi: u32,
    /// What a program did wrong, the first time: tests fail with it
    pub mistake: Option<String>,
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
                let n = o as usize / 0x40;
                let c = &mut self.ch[n];
                match o & 0x3f {
                    0 => {
                        // Seen with the card; inferred for the other peripherals and for copies
                        let old = c.last.unwrap_or(v);
                        let starts = v & (RESET | 1) == 1;
                        if starts && c.counted && v != old {
                            self.mistake.get_or_insert(format!(
                                "DMA channel {n} was not reset: if still on, its count started it with control {old:#x}, before \
                                 {v:#x} was written. Reset the channel first"
                            ));
                        }
                        (c.last, c.counted) = (starts.then_some(v), false);
                        c.ctrl = v;
                        if v & RESET != 0 {
                            // The addresses stay (seen)
                            (c.ctrl, c.stray) = (0, false);
                        }
                        c.active = c.ctrl & 1 != 0 && c.count > 0;
                    }
                    4 => c.src = v,
                    8 => c.dst = v,
                    0xc => {
                        c.count = v;
                        // A channel that is still on starts at once, as its old control says (seen with the card).
                        // The stock firmware uses it for double buffers, left on by the interrupt handler (0x19E2C):
                        // the length comes after the two addresses (read, 0x1AECC to 0x1AEEC)
                        let on = c.ctrl & 1 != 0;
                        c.stray = on && c.ctrl & FROM_PERIPHERAL != 0 && c.dst == SDC_DATA_OUT;
                        c.active |= on && !c.stray;
                        c.counted = true;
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
    /// A transfer with the card is over; the channel stays on. Whether it began before the control for it was written.
    pub fn card_done(&mut self, n: usize) -> bool {
        let c = &mut self.ch[n];
        (c.active, c.count) = (false, 0);
        self.status |= 1 << n;
        std::mem::take(&mut c.stray)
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

#[cfg(test)]
mod tests {
    use super::*;
    const READ: u32 = 0x2698D;
    const WRITE: u32 = 0x2654D;

    /// A write to the card after a read; whether it began in the read's direction
    fn write_after_read(reset: bool) -> bool {
        let mut d = DmaCtl::default();
        for (o, v) in [
            (4, SDC_DATA_OUT + 4),
            (8, 0x2000_0000),
            (0xC, 128),
            (0, READ),
        ] {
            d.write(o, v);
        }
        assert!(d.ready(0).is_some() && !d.card_done(0));
        // On still, with nothing left to do (seen)
        assert_eq!((d.ch[0].ctrl, d.ch[0].count, d.status), (READ, 0, 1));
        assert!(d.ready(0).is_none());
        if reset {
            d.write(0, 0x200);
        }
        for (o, v) in [(4, 0x2000_0000), (8, SDC_DATA_OUT), (0xC, 128), (0, WRITE)] {
            d.write(o, v);
        }
        assert!(d.ready(0).is_some());
        d.card_done(0)
    }
    #[test]
    fn a_channel_left_on() {
        assert!(write_after_read(false));
        assert!(!write_after_read(true));
    }
    /// For any peripheral: what a count on a channel that is on, then this control, are taken for
    fn next_on_channel_2(old: u32, between: Option<u32>, new: Option<u32>) -> Option<String> {
        let mut d = DmaCtl::default();
        for (o, v) in [(0x8C, 64), (0x80, old)] {
            d.write(o, v);
        }
        d.done(2);
        between.map(|v| d.write(0x80, v));
        d.write(0x8C, 64);
        new.map(|v| d.write(0x80, v));
        d.mistake
    }
    #[test]
    fn another_control_after_the_count_is_a_mistake() {
        const SOUND: u32 = 0x554D;
        const MICROPHONE: u32 = 0x698D;
        let said = next_on_channel_2(MICROPHONE, None, Some(SOUND)).unwrap();
        assert!(
            said.contains("channel 2") && said.contains("0x698d"),
            "{said}"
        );
        // After a copy too
        assert!(next_on_channel_2(0x22109, None, Some(0x1109)).is_some());
        // A stream, the same again, the end of a stream, and a channel that was reset
        assert_eq!(next_on_channel_2(SOUND, None, None), None);
        assert_eq!(next_on_channel_2(SOUND, None, Some(SOUND)), None);
        assert_eq!(next_on_channel_2(SOUND, None, Some(RESET)), None);
        assert_eq!(next_on_channel_2(SOUND, None, Some(0)), None);
        assert_eq!(
            next_on_channel_2(MICROPHONE, Some(RESET), Some(SOUND)),
            None
        );
    }
}
