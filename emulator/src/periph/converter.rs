//! 0xC0240000: the image converter, the last stage before the display (read in the stock firmware, 0x137A0 to 0x13AB8,
//! with its one caller at 0x64080). It turns the upright picture by a quarter for the frame buffer: the stock firmware
//! calls this "picture rotate" (0x782E8), its sources are upright (run) and the frame buffer is turned (seen).
//!
//! +0 and +0x20 source, +4 destination, +8 width, +0xC height, both of the source. +0x10: bits 2-0 mode, 5-4 and 13-12
//! pixel format, 9 interrupt enable, 11 and 16 always set by the stock firmware. +0x14 bit 0 start, reads 1 while busy,
//! +0x18 bit 0 done (write 1 to clear), IRQ 64.
//!
//! The stock firmware uses one setting only, 0x12A00, for 320x240 RGB565 (run); only that one is modelled, for any
//! size. With another nothing is written, and the log says "not modelled". GUESS: it is over at once.
use crate::log::Model;

/// Mode 0, RGB565 to RGB565, without the interrupt enable
const SETTING: u32 = 0x1_2800;
const INTERRUPT: u32 = 1 << 9;

pub struct Conversion {
    pub from: u32,
    pub to: u32,
    pub width: usize,
    pub height: usize,
}

impl Conversion {
    /// The turned copy: the pixel (x, y) goes to x * height + height - 1 - y. RGB565, two bytes a pixel.
    pub fn turned(&self, source: &[u8]) -> Vec<u8> {
        turned(source, self.width, self.height)
    }
}

fn turned(source: &[u8], width: usize, height: usize) -> Vec<u8> {
    let source = source.as_chunks::<2>().0;
    let mut out = Vec::with_capacity(2 * width * height);
    for x in 0..width {
        for y in (0..height).rev() {
            out.extend(source[y * width + x]);
        }
    }
    out
}

/// The way back, from a frame buffer to a picture of `width` by `height`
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
    /// A conversion has started, for the bus to do
    pub started: Option<Conversion>,
}

impl ImageConverter {
    pub fn read(&self, o: u32) -> Option<(u32, Model)> {
        match o {
            0 => Some((self.source, Model::Modelled)),
            4 => Some((self.target, Model::Modelled)),
            8 => Some((self.size.0, Model::Modelled)),
            0xc => Some((self.size.1, Model::Modelled)),
            0x10 => Some((self.ctrl, Model::Modelled)),
            0x14 => Some((0, Model::Guess)),
            0x18 => Some((self.done as u32, Model::Guess)),
            _ => None,
        }
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0 => self.source = v,
            4 => self.target = v,
            8 => self.size.0 = v & 0xfff,
            0xc => self.size.1 = v & 0xfff,
            0x10 => self.ctrl = v,
            0x14 if v & 1 != 0 => {
                self.done = true;
                if self.ctrl & !INTERRUPT != SETTING {
                    return Model::Unmodelled;
                }
                self.started = Some(Conversion {
                    from: self.source,
                    to: self.target,
                    width: self.size.0 as usize,
                    height: self.size.1 as usize,
                });
                return Model::Guess;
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
        let there = turned(&source, 3, 2);
        let pixels: Vec<u8> = there.iter().step_by(2).copied().collect();
        assert_eq!(pixels, [3, 0, 4, 1, 5, 2]);
        assert_eq!(upright(&there, 3, 2), source);
    }
}
