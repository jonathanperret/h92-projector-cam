//! 0xC0240000: the image converter, the datasheet's rotation engine (read in the stock firmware, 0x137A0 to 0x13AB8,
//! with its one caller at 0x64080; its seven modes seen on the camera: docs/hardware/examples.md, turn). The stock
//! firmware turns its upright picture with it for the framebuffer.
//!
//! +0 and +0x20 source, +4 destination, +8 width, +0xC height, both of the source. +0x10: bits 2-0 mode, 5-4 and 13-12
//! pixel format, 9 interrupt enable, 11 to be set, 16 without effect (seen). +0x14 bit 0 start, reads 1 while busy,
//! +0x18 bit 0 done (write 1 to clear), IRQ 64.
//!
//! Only RGB565 to RGB565 is modelled, for any size. With another format nothing is written, and the log says "not
//! modelled". The camera reads the source by columns, from the left, all the time (seen in mode
//! 0: at 500 of 1270 us, 96 of 240 columns had been read, in all lines). Here the picture is read and written whole at the
//! end: a program that changes it earlier shows here, wherever it does.
use crate::log::Model;

const MODE: u32 = 7;
const INTERRUPT: u32 = 1 << 9;
/// Without it "done" never comes (seen). GUESS: nor is anything written.
const NEEDED: u32 = 1 << 11;
/// Bits 5-4 and 13-12, the formats, and their value for RGB565
const FORMATS: u32 = 3 << 4 | 3 << 12;
const RGB565: u32 = 2 << 12;
/// +0x18 besides bit 0 (seen)
const STATUS: u32 = 0x600e;
/// CPU cycles for 1000 pixels at 144 MHz: 2.66, 1.94 and 1.96 ms for 320x240 in modes 0, 1 and 3 (seen). GUESS: the
/// others take as long as those that are most like them, and all follow the CPU's clock.
const PACE: [u64; 7] = [4988, 3638, 4988, 3675, 3638, 4988, 4988];

#[derive(Clone, Copy)]
pub struct Conversion {
    pub from: u32,
    pub to: u32,
    pub width: usize,
    pub height: usize,
    /// 0 to 6
    pub mode: usize,
}

impl Conversion {
    /// The converted copy. RGB565, two bytes a pixel.
    pub fn convert(&self, source: &[u8]) -> Vec<u8> {
        let source = source.as_chunks::<2>().0;
        let (w, h) = (self.width, self.height);
        // Modes 0, 2, 5 and 6 exchange width and height
        let (across, down) = match self.mode {
            1 | 3 | 4 => (w, h),
            _ => (h, w),
        };
        let mut out = Vec::with_capacity(2 * w * h);
        for y in 0..down {
            for x in 0..across {
                let (from_x, from_y) = match self.mode {
                    0 => (y, h - 1 - x),
                    1 => (w - 1 - x, h - 1 - y),
                    2 => (w - 1 - y, x),
                    3 => (w - 1 - x, y),
                    4 => (x, h - 1 - y),
                    5 => (y, x),
                    _ => (w - 1 - y, h - 1 - x),
                };
                out.extend(source[from_y * w + from_x]);
            }
        }
        out
    }
}

/// The way back, from a framebuffer to a picture of `width` by `height`
pub fn upright(buffer: &[u8], width: usize, height: usize) -> Vec<u8> {
    let buffer = buffer.as_chunks::<2>().0;
    let mut out = Vec::with_capacity(2 * width * height);
    for y in 0..height {
        for x in 0..width {
            out.extend(buffer[x * height + height - 1 - y]);
        }
    }
    out
}

#[derive(Default)]
pub struct ImageConverter {
    ctrl: u32,
    done: bool,
    source: u32,
    target: u32,
    size: (u32, u32),
    /// The one under way, None if its result is not modelled, and the clock cycles left
    under_way: Option<(Option<Conversion>, u64)>,
    /// A conversion has ended, for the bus to do
    pub ended: Option<Conversion>,
}

impl ImageConverter {
    /// True when `ended` is there for the bus.
    pub fn advance(&mut self, cycles: u64) -> bool {
        let Some((conversion, left)) = &mut self.under_way else {
            return false;
        };
        *left = left.saturating_sub(cycles);
        if *left > 0 {
            return false;
        }
        self.ended = *conversion;
        self.under_way = None;
        self.done = true;
        self.ended.is_some()
    }
    pub fn read(&self, o: u32) -> Option<(u32, Model)> {
        match o {
            0 => Some((self.source, Model::Modelled)),
            4 => Some((self.target, Model::Modelled)),
            8 => Some((self.size.0, Model::Modelled)),
            0xc => Some((self.size.1, Model::Modelled)),
            0x10 => Some((self.ctrl, Model::Modelled)),
            0x14 => Some((self.under_way.is_some() as u32, Model::Modelled)),
            0x18 => Some((STATUS | self.done as u32, Model::Modelled)),
            _ => None,
        }
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0 => self.source = v,
            4 => self.target = v,
            8 => self.size.0 = v,
            0xc => self.size.1 = v,
            0x10 => self.ctrl = v,
            0x14 if v & 1 != 0 => {
                // GUESS: a start is ignored while one is under way
                if self.ctrl & NEEDED == 0 || self.under_way.is_some() {
                    return Model::Guess;
                }
                let mode = (self.ctrl & MODE) as usize;
                let known = mode < PACE.len() && self.ctrl & FORMATS == RGB565;
                let conversion = known.then_some(Conversion {
                    from: self.source,
                    to: self.target,
                    width: self.size.0 as usize,
                    height: self.size.1 as usize,
                    mode,
                });
                let pace = PACE.get(mode).unwrap_or(&PACE[0]);
                let time = (self.size.0 * self.size.1) as u64 * pace / 1000;
                self.under_way = Some((conversion, time.max(1)));
                if !known {
                    return Model::Unmodelled;
                }
            }
            0x18 => self.done &= v & 1 == 0,
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }
    pub fn pending(&self) -> bool {
        self.done && self.ctrl & INTERRUPT != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quarter_turn_and_back() {
        // 3 wide, 2 high
        let source: Vec<u8> = (0..6u16).flat_map(|p| p.to_le_bytes()).collect();
        let c = Conversion {
            from: 0,
            to: 0,
            width: 3,
            height: 2,
            mode: 0,
        };
        let there = c.convert(&source);
        let pixels: Vec<u8> = there.iter().step_by(2).copied().collect();
        assert_eq!(pixels, [3, 0, 4, 1, 5, 2]);
        assert_eq!(upright(&there, 3, 2), source);
    }

    #[test]
    fn needs_bit_11() {
        let mut c = ImageConverter::default();
        for (o, v) in [(8, 32), (0xc, 16), (0x10, 0x1_2000), (0x14, 1)] {
            c.write(o, v);
        }
        assert!(!c.advance(1 << 40));
        assert_eq!(c.read(0x18).unwrap().0, 0x600e);
        c.write(0x10, 0x2800);
        c.write(0x14, 1);
        assert_eq!(c.read(0x14).unwrap().0, 1);
        assert!(!c.advance(100) && c.advance(1 << 40));
        assert_eq!([0x14, 0x18].map(|o| c.read(o).unwrap().0), [0, 0x600f]);
        c.write(0x18, 1);
        assert_eq!(c.read(0x18).unwrap().0, 0x600e);
    }
}
