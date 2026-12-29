//! SCALER0, 0xD1300000, and SCALER1, 0xD1400000: two copies of a picture scaler. Read in the firmware's driver,
//! 0x6247C to 0x62E60, and its interrupt handler, 0x97DD4.
//! The names are the maker's for related chips, whose scalers have the same registers up to +0x24, but with other bits in
//! the first; from +0x28 on they differ. The same facts are in docs/hardware/soc/scaler.md.
//!
//! +0x00 R_SCALER_CTRL: bit 0 start, bit 1 go on with the next input part, bit 2 reset, bit 3 start the output again,
//!    bits 6-4 input format, bits 10-8 output format (see pixels.rs)
//! +0x04 R_SCALER_OUT_BOND_COLOR: colour outside the picture (Y, Cb, Cr), used if bit 31 is set
//! +0x08 R_SCALER_OUT_WIDTH: bits 12-0 output width - 1, bits 28-16 where the picture starts in the line
//! +0x0C R_SCALER_OUT_HEIGHT: output height - 1
//! +0x10 +0x14 R_SCALER_X_FACTOR, _Y_FACTOR: input pixels per output pixel, 16.16
//! +0x18 +0x1C R_SCALER_X_START, _Y_START: where the input starts, 16.16
//! +0x20 +0x24 R_SCALER_IN_WIDTH, _IN_HEIGHT: input width - 1 and height - 1
//! +0x28 +0x2C output addresses, used in turn if +0x30 bit 15 is set, for +0x30 bits 12-0 lines each
//! +0x30 bits 18-16 lines in an input part: 0 all, else 8, 16, 32 ... 256
//! +0x48 input address
//! +0x4C +0x78 +0x7C a second output: bit 14 on, bits 12-0 lines for each address
//! +0x80 interrupt enable, +0x84 status, write 1 to clear: 1 all the output is done, 5 and 6 the buffer at +0x28 or
//!    +0x2C is full, 8 an input part is used up, 17 end of a picture, 18 and 19 the buffer at +0x78 or +0x7C is full
//! +0xA0 the address in use, one bit for each: 28 +0x28, 29 +0x2C, 30 +0x78, 31 +0x7C (from 0x62DC0 and 0x7A348)
//!
//! Address 0xF8500000 stands for "none". An input there comes straight from the image processor: see `direct`.
use crate::bus::Bus;
use crate::log::Model;
use crate::pixels::{Format, Line};

const START: u32 = 1 << 0;
const NEXT_PART: u32 = 1 << 1;
const RESET: u32 = 1 << 2;
const OUTPUT_AGAIN: u32 = 1 << 3;

const DONE: u32 = 1 << 1;
const PART_USED: u32 = 1 << 8;
const END_OF_PICTURE: u32 = 1 << 17;
/// Status bits for the two addresses of each output
const FULL: [[u32; 2]; 2] = [[1 << 5, 1 << 6], [1 << 18, 1 << 19]];

const NOWHERE: u32 = 0xf850_0000;
/// GUESS: output pixels per CPU clock cycle
const SPEED: u64 = 1;

pub struct Scaler {
    regs: [u32; 64],
    status: u32,
    running: bool,
    /// The last input lines, and the number of the first of them
    lines: Vec<Line>,
    first: usize,
    parts: usize,
    /// Output lines done
    y: usize,
    /// For each output: which address is in use, and lines written there
    buffers: [(usize, usize); 2],
    wait: u64,
}

impl Default for Scaler {
    fn default() -> Self {
        Scaler {
            regs: [0; 64],
            status: 0,
            running: false,
            lines: Vec::new(),
            first: 0,
            parts: 0,
            y: 0,
            buffers: Default::default(),
            wait: 0,
        }
    }
}

impl Scaler {
    fn reg(&self, o: usize) -> u32 {
        self.regs[o / 4]
    }
    fn size(&self, o: usize) -> usize {
        (self.reg(o) & 0x1fff) as usize + 1
    }
    fn part_lines(&self) -> usize {
        let all = self.size(0x24);
        match self.reg(0x30) >> 16 & 7 {
            0 => all,
            n => all.min(4 << n),
        }
    }

    pub fn read(&self, o: u32) -> Option<(u32, Model)> {
        let v = match o {
            0x84 => self.status,
            0xa0 => {
                let [a, b] = self.buffers.map(|b| b.0);
                1 << (28 + a) | 1 << (30 + b)
            }
            _ => return Some((*self.regs.get(o as usize / 4)?, Model::Modelled)),
        };
        Some((v, Model::Modelled))
    }

    pub fn write(&mut self, o: u32, v: u32) -> Model {
        let Some(r) = self.regs.get_mut(o as usize / 4) else {
            return Model::Unmodelled;
        };
        *r = v;
        match o {
            0 => {
                *r = v & !(NEXT_PART | RESET | OUTPUT_AGAIN);
                if v & RESET != 0 || v & START == 0 {
                    self.stop();
                } else if !self.running {
                    self.stop();
                    self.running = true;
                    self.regs[0] |= START;
                    self.schedule();
                } else if v & (NEXT_PART | OUTPUT_AGAIN) != 0 {
                    self.schedule();
                }
            }
            0x84 => self.status &= !v,
            4..=0x30 | 0x48 | 0x4c | 0x78..=0x80 => {}
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }

    fn stop(&mut self) {
        self.running = false;
        self.regs[0] &= !START;
        self.lines.clear();
        (self.first, self.parts, self.y) = (0, 0, 0);
        self.buffers = Default::default();
        self.wait = 0;
    }

    fn schedule(&mut self) {
        // A picture from the image processor comes when it comes
        if self.direct().is_none() {
            let (w, h) = (self.size(8), self.size(0xc));
            let part = h * self.part_lines() / self.size(0x24);
            self.wait = (w * part) as u64 / SPEED + 1;
        }
    }

    /// True when `work` is due.
    pub fn advance(&mut self, cycles: u64) -> bool {
        if self.wait == 0 {
            return false;
        }
        self.wait = self.wait.saturating_sub(cycles);
        self.wait == 0
    }

    pub fn pending(&self) -> bool {
        self.status & self.reg(0x80) != 0
    }

    /// If the scaler is started and its input comes straight from the image processor: the size it expects.
    /// The image processor then gives each picture to `picture`.
    pub fn direct(&self) -> Option<(usize, usize)> {
        (self.running && self.reg(0x48) == NOWHERE).then(|| (self.size(0x20), self.size(0x24)))
    }

    /// One picture from the image processor. The scaler stays started, and the output addresses go on in turn.
    /// INFERRED from the preview (0x79124, handler 0x79D24): not run yet.
    pub fn picture(&mut self, lines: Vec<Line>, bus: &mut Bus) {
        (self.first, self.y, self.lines) = (0, 0, lines);
        self.put_out(bus);
        self.status |= END_OF_PICTURE;
    }

    /// Takes one input part. The bus calls it when `advance` says so.
    pub fn work(&mut self, bus: &mut Bus) {
        let (w, h, n) = (self.size(0x20), self.size(0x24), self.part_lines());
        let from = self.parts * n;
        if from < h {
            let n = n.min(h - from);
            if let Some(f) = Format::input(self.reg(0) >> 4 & 7) {
                let d = bus.peek(self.reg(0x48), f.bytes(w, n));
                self.lines.extend(f.read(&d, w, n));
            }
            self.parts += 1;
        }
        self.put_out(bus);
        if self.y == self.size(0xc) {
            self.stop();
            self.status |= DONE;
        } else {
            self.status |= PART_USED;
        }
    }

    /// Puts out the lines for which the input is there.
    fn put_out(&mut self, bus: &mut Bus) {
        let Some(format) = Format::output(self.reg(0) >> 8 & 7) else {
            self.y = self.size(0xc);
            return;
        };
        let (in_h, out_h) = (self.size(0x24), self.size(0xc));
        while self.y < out_h {
            let at = self.reg(0x1c) as u64 + self.y as u64 * self.reg(0x14) as u64;
            let (row, part) = ((at >> 16) as usize, (at & 0xffff) as u32);
            let below = (row + 1).min(in_h - 1);
            if row < in_h && below >= self.first + self.lines.len() {
                break;
            }
            let line = self.line(row, below, part);
            for k in 0..2 {
                self.store(k, format, &line, bus);
            }
            self.y += 1;
            // Lines above this one are not needed again
            let old = row.saturating_sub(self.first).min(self.lines.len());
            self.lines.drain(..old);
            self.first += old;
        }
    }

    /// GUESS: linear interpolation.
    fn line(&self, row: usize, below: usize, part: u32) -> Line {
        let (in_w, in_h, out_w) = (self.size(0x20), self.size(0x24), self.size(8));
        let start = self.reg(8) as usize >> 16 & 0x1fff;
        // The input has the kind of colours of its format, and so has the line
        let yuv = self.lines.first().is_none_or(|l| l.yuv);
        let outside = match self.reg(4).to_be_bytes() {
            [on, y, cb, cr] if yuv && on & 0x80 != 0 => [y, cb, cr],
            _ if yuv => [0, 128, 128],
            _ => [0; 3],
        };
        let mut pixels = vec![outside; out_w];
        if row < in_h {
            let a = &self.lines[row - self.first].pixels;
            let b = &self.lines[below - self.first].pixels;
            for (x, p) in pixels.iter_mut().enumerate().skip(start) {
                let at = self.reg(0x18) as u64 + (x - start) as u64 * self.reg(0x10) as u64;
                let (left, across) = ((at >> 16) as usize, (at & 0xffff) as u32);
                if left >= in_w {
                    break;
                }
                let right = (left + 1).min(in_w - 1);
                let mix = |a: u8, b: u8, f: u32| (a as u32 * (0x10000 - f) + b as u32 * f) >> 16;
                for c in 0..3 {
                    let top = mix(a[left][c], a[right][c], across) as u8;
                    let bottom = mix(b[left][c], b[right][c], across) as u8;
                    p[c] = mix(top, bottom, part) as u8;
                }
            }
        }
        Line { yuv, pixels }
    }

    fn store(&mut self, k: usize, format: Format, line: &Line, bus: &mut Bus) {
        let (addresses, ctrl) = [(0x28, self.reg(0x30)), (0x78, self.reg(0x4c))][k];
        let in_turn = ctrl & [1 << 15, 1 << 14][k] != 0;
        if k == 1 && !in_turn {
            return;
        }
        let all = self.size(0xc);
        let lines = match ctrl as usize & 0x1fff {
            n if in_turn && n > 0 => n.min(all),
            _ => all,
        };
        let (which, at) = self.buffers[k];
        let to = self.reg(addresses + 4 * which);
        if to != NOWHERE {
            for (o, d) in format.write_line(line, lines, at) {
                bus.poke(to.wrapping_add(o as u32), &d);
            }
        }
        self.buffers[k].1 += 1;
        if in_turn && at + 1 == lines {
            self.status |= FULL[k][which];
            self.buffers[k] = (which ^ 1, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bus() -> Bus {
        let mut b = Bus::new(vec![0; 0x8000], vec![0; 0x100]);
        b.sdram_at_0 = true;
        b
    }
    fn scaler(input: (u32, u32), output: (u32, u32)) -> Scaler {
        let mut s = Scaler::default();
        for (o, v) in [
            (0x08, output.0 - 1),
            (0x0c, output.1 - 1),
            (0x10, (input.0 << 16) / output.0),
            (0x14, (input.1 << 16) / output.1),
            (0x20, input.0 - 1),
            (0x24, input.1 - 1),
            (0x28, 0x4000),
            (0x2c, 0x5000),
            (0x80, !0),
        ] {
            s.write(o, v);
        }
        s
    }
    const WHITE: [u8; 2] = [0xff, 0xff];

    /// 32 lines in parts of 8, halved: black but for the lines 16 to 23.
    #[test]
    fn halves_a_picture_given_in_parts() {
        let mut bus = bus();
        let mut s = scaler((16, 32), (8, 16));
        s.write(0x30, 1 << 16);
        s.write(0x48, 0x1000);
        s.write(0, 4 << 8 | 4 << 4 | START);
        for part in 0..4 {
            let y = if part == 2 { 255 } else { 0 };
            bus.poke(0x1000, &[y, 128].repeat(16 * 8));
            assert_eq!(s.status, 0);
            while !s.advance(100) {}
            s.work(&mut bus);
            assert!(s.pending());
            assert_eq!(s.status, if part < 3 { PART_USED } else { DONE });
            s.write(0x84, !0);
            if part < 3 {
                let ctrl = s.read(0).unwrap().0;
                s.write(0, ctrl | NEXT_PART);
            }
        }
        let out = bus.peek(0x4000, 2 * 8 * 16);
        for (y, line) in out.chunks(16).enumerate() {
            let expected = if (8..12).contains(&y) { WHITE } else { [0; 2] };
            assert_eq!(line, expected.repeat(8), "line {y}");
        }
    }

    /// Pictures from the image processor go to the two addresses in turn.
    #[test]
    fn direct_pictures_take_turns() {
        let mut bus = bus();
        let mut s = scaler((8, 8), (4, 4));
        s.write(0x48, NOWHERE);
        s.write(0x30, 1 << 15 | 4);
        assert_eq!(s.direct(), None);
        s.write(0, 4 << 8 | START);
        assert_eq!(s.direct(), Some((8, 8)));
        for (full, at) in [(1 << 5, 0x4000), (1 << 6, 0x5000), (1 << 5, 0x4000)] {
            let line = Line {
                yuv: true,
                pixels: vec![[255, 128, 128]; 8],
            };
            bus.poke(at, &[0; 32]);
            s.picture(vec![line; 8], &mut bus);
            assert_eq!(s.status, full | END_OF_PICTURE);
            assert_eq!(bus.peek(at, 32), WHITE.repeat(16));
            s.write(0x84, !0);
        }
    }
}
