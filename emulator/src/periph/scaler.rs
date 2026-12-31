//! SCALER0, 0xD1300000, and SCALER1, 0xD1400000: two copies of a picture scaler. Read in the stock firmware's driver,
//! 0x6247C to 0x62E60, and its interrupt handler, 0x97DD4.
//! The names are the maker's for related chips, whose scalers have the same registers up to +0x24, but with other bits in
//! the first; from +0x28 on they differ. The same facts are in docs/hardware/soc/scaler.md.
//!
//! +0x00 R_SCALER_CTRL: bit 0 start, bit 1 go on with the next input part, bit 2 reset, bit 3 go on after a full
//!    buffer, bits 6-4 and 19-16 input format, bits 10-8 output format (see pixels.rs), bit 12 as bit 14 of +0x4C,
//!    bits 31-28 the settings have changed
//! +0x04 R_SCALER_OUT_BOND_COLOR: colour outside the picture (Y, Cb, Cr), used if bit 31 is set
//! +0x08 R_SCALER_OUT_WIDTH: bits 12-0 output width - 1, bits 28-16 where the picture starts in the line
//! +0x0C R_SCALER_OUT_HEIGHT: output height - 1
//! +0x10 +0x14 R_SCALER_X_FACTOR, _Y_FACTOR: input pixels per output pixel, 16.16; the inverse if +0x3C bit 16
//!    (across) or 17 (down) is set, as when the preview is made smaller (0x79124)
//! +0x18 +0x1C R_SCALER_X_START, _Y_START: where the input starts, 16.16
//! +0x20 +0x24 R_SCALER_IN_WIDTH, _IN_HEIGHT: input width - 1 and height - 1
//! +0x28 +0x2C output addresses, used in turn if +0x30 bit 15 is set (always for the image processor's pictures), for
//!    +0x30 bits 12-0 lines each
//! +0x30 bits 18-16 lines in an input part: 0 all, else 8, 16, 32 ... 256
//! +0x48 input address
//! +0x4C +0x78 +0x7C a second output, the input before scaling (*run*: photos and videos are made from it), always as
//!    packed 4:2:0 (*run*: the encoder gets it so, also when the first output is RGB565): bit 14 on, bits 12-0 lines
//!    for each address
//! +0x80 interrupt enable, +0x84 status, write 1 to clear: 1 all the output is done, 5 and 6 the buffer at +0x28 or
//!    +0x2C is full, 8 an input part is used up, 15 the new settings are in use, 17 end of a picture,
//!    18 and 19 the buffer at +0x78 or +0x7C is full
//! +0xA0 the address in use, one bit for each: 28 +0x28, 29 +0x2C, 30 +0x78, 31 +0x7C (from 0x62DC0 and 0x7A348)
//!
//! +0xC8 where the input comes from (0x62CEC): bit 16 the memory, else bits 3-0 not 0 the image processor
//!
//! Address 0xF8500000 stands for "none".
use crate::bus::Bus;
use crate::log::Model;
use crate::pixels::{Format, Line};

const START: u32 = 1 << 0;
const NEXT_PART: u32 = 1 << 1;
const RESET: u32 = 1 << 2;
const OUTPUT_AGAIN: u32 = 1 << 3;

const MEMORY: u32 = 1 << 16;

/// The settings have changed (0x62A00); the bits fall when the next picture has used them (0x62A20)
const CHANGED: u32 = 0xf << 28;
const CHANGE_DONE: u32 = 1 << 15;

const DONE: u32 = 1 << 1;
const PART_USED: u32 = 1 << 8;
const END_OF_PICTURE: u32 = 1 << 17;
/// Status bits for the two addresses of each output
const FULL: [[u32; 2]; 2] = [[1 << 5, 1 << 6], [1 << 18, 1 << 19]];

/// The two addresses of the first output are used in turn
const IN_TURN: u32 = 1 << 15;
const SECOND_ON: u32 = 1 << 14;

const NOWHERE: u32 = 0xf850_0000;
/// CPU clock cycles for 1000 output pixels: 0.611 ms for 160 x 240 to 240 x 320, and 0.772 ms from 4:2:0 (seen). GUESS:
/// the size of the input counts for nothing.
const PACE: u64 = 1146;
const PACE_420: u64 = 1447;
/// Set with `DONE`, roles unknown (seen: the flags read 0x33 then)
const WITH_DONE: u32 = 1 << 0 | 1 << 4;
/// Input lines taken together from a picture of the image processor
const STEP: usize = 8;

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
    /// A buffer is full, and the output goes on when bit 3 of +0x00 is written
    paused: bool,
    wait: u64,
    /// The picture that comes from the image processor
    frame: Option<Frame>,
    /// For each output: where the buffer in use is, for those pictures
    taken: [u32; 2],
    /// The last line of the image processor's pictures that went to the memory: the step, and the address
    pub last_camera_line: Option<(u64, u32)>,
}

struct Frame {
    lines: std::vec::IntoIter<Line>,
    /// The registers when it started: new settings count from the next picture on
    regs: [u32; 64],
    /// Clock cycles for `STEP` lines
    time: u64,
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
            paused: false,
            wait: 0,
            frame: None,
            taken: [NOWHERE; 2],
            last_camera_line: None,
        }
    }
}

impl Scaler {
    fn reg(&self, o: usize) -> u32 {
        self.regs[o / 4]
    }
    /// A setting of the picture that is being made
    fn set(&self, o: usize) -> u32 {
        self.frame.as_ref().map_or(self.reg(o), |f| f.regs[o / 4])
    }
    fn size(&self, o: usize) -> usize {
        (self.set(o) & 0x1fff) as usize + 1
    }
    /// Input pixels per output pixel, 16.16
    fn step(&self, factor: usize, reduce: u32) -> u64 {
        match self.set(factor) as u64 {
            f if f > 0 && self.set(0x3c) & reduce != 0 => (1 << 32) / f,
            f => f,
        }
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
        let before = std::mem::replace(r, v);
        match o {
            0 => {
                *r = v & !(NEXT_PART | RESET | OUTPUT_AGAIN);
                // From the memory they read 0 at once (seen)
                if !self.is_direct() {
                    self.regs[0] &= !CHANGED;
                }
                if v & RESET != 0 || v & START == 0 {
                    self.stop();
                } else if !self.running
                    && before & START != 0
                    && v & (NEXT_PART | OUTPUT_AGAIN) != 0
                {
                    // GUESS: nothing to go on with after the end
                } else if !self.running {
                    self.stop();
                    self.running = true;
                    self.regs[0] |= START;
                    // GUESS: the first ones are taken at the start
                    self.taken = [self.reg(0x28), self.reg(0x78)];
                    self.schedule();
                } else if v & (NEXT_PART | OUTPUT_AGAIN) != 0 {
                    self.paused &= v & OUTPUT_AGAIN == 0;
                    self.schedule();
                }
            }
            0x84 => self.status &= !v,
            4..=0x30 | 0x3c | 0x48 | 0x4c | 0x78..=0x80 | 0xc8 => {}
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
        self.paused = false;
        self.wait = 0;
        self.frame = None;
    }

    fn input(&self) -> Option<Format> {
        Format::input(self.reg(0) >> 4 & 7, self.reg(0) >> 16 & 15)
    }

    fn schedule(&mut self) {
        // A picture from the image processor comes when it comes
        // From the memory, RGB565 or anything else that is no input format never ends (seen)
        if !self.is_direct() && self.input().is_some() {
            let (w, h) = (self.size(8), self.size(0xc));
            let pace = if self.input() == Some(Format::Yuv420) {
                PACE_420
            } else {
                PACE
            };
            let part = h * self.part_lines() / self.size(0x24);
            // It stops where a buffer is full: large photos are made in 32 lines at a time
            let mut lines = part.min(h - self.y);
            let buffer = self.reg(0x30) as usize & 0x1fff;
            if self.reg(0x30) & IN_TURN != 0 && buffer > 0 {
                lines = lines.min(buffer - self.buffers[0].1.min(buffer));
            }
            self.wait = (w * lines) as u64 * pace / 1000 + 1;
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

    fn is_direct(&self) -> bool {
        let source = self.reg(0xc8);
        source & 0xf != 0 && source & MEMORY == 0
    }

    /// If the scaler is started and its input comes straight from the image processor: the size it expects.
    /// The image processor then gives each picture to `picture`, unless one is still on its way.
    pub fn direct(&self) -> Option<(usize, usize)> {
        (self.running && self.is_direct() && self.frame.is_none())
            .then(|| (self.size(0x20), self.size(0x24)))
    }

    /// A picture starts to come from the image processor; `time` is how long it takes, in clock cycles. The scaler
    /// stays started, and the output addresses go on in turn.
    pub fn picture(&mut self, lines: Vec<Line>, time: u64) {
        (self.first, self.y) = (0, 0);
        self.lines.clear();
        let time = time * STEP as u64 / lines.len().max(STEP) as u64;
        self.frame = Some(Frame {
            lines: lines.into_iter(),
            regs: self.regs,
            time,
        });
        self.wait = time;
        if self.reg(0) & CHANGED != 0 {
            self.regs[0] &= !CHANGED;
            self.status |= CHANGE_DONE;
        }
    }

    /// The next lines of a picture from the image processor, which does not wait.
    fn direct_lines(&mut self, bus: &mut Bus) {
        let height = self.size(0x24);
        let Some(f) = &mut self.frame else {
            return;
        };
        let from = height - f.lines.len();
        let lines: Vec<Line> = f.lines.by_ref().take(STEP).collect();
        let (last, time) = (f.lines.len() == 0, f.time);
        self.copy_input(&lines, from, bus);
        self.lines.extend(lines);
        self.put_out(bus);
        if last {
            self.frame = None;
            self.status |= END_OF_PICTURE;
        } else {
            self.wait = time;
        }
    }

    /// There is input for the next output line.
    fn unfinished(&self) -> bool {
        let (_, below, _) = self.source(self.y);
        self.y < self.size(0xc) && below < self.first + self.lines.len()
    }

    /// For an output line: the input line, the one below it, and how far it is between them, 0 to 0xFFFF
    fn source(&self, y: usize) -> (usize, usize, u32) {
        let at = self.set(0x1c) as u64 + y as u64 * self.step(0x14, 1 << 17);
        let row = (at >> 16) as usize;
        (
            row,
            (row + 1).min(self.size(0x24) - 1),
            (at & 0xffff) as u32,
        )
    }

    /// Takes one input part. The bus calls it when `advance` says so.
    pub fn work(&mut self, bus: &mut Bus) {
        if self.frame.is_some() {
            return self.direct_lines(bus);
        }
        let (w, h, n) = (self.size(0x20), self.size(0x24), self.part_lines());
        let from = self.parts * n;
        // Once a buffer was full, the part before is used first
        if from < h && !self.unfinished() {
            let n = n.min(h - from);
            if let Some(f) = self.input() {
                let d = bus.peek(self.reg(0x48), f.bytes(w, n));
                let lines = f.read(&d, w, n);
                self.copy_input(&lines, from, bus);
                self.lines.extend(lines);
            }
            self.parts += 1;
        }
        self.put_out(bus);
        if self.y == self.size(0xc) {
            self.stop();
            // It stays set after the end (seen)
            self.regs[0] |= START;
            self.status |= DONE | WITH_DONE;
        } else if !self.paused {
            self.status |= PART_USED;
        }
    }

    /// The second output, if it is on: the input lines from number `from` on, as they are.
    fn copy_input(&mut self, lines: &[Line], from: usize, bus: &mut Bus) {
        if self.reg(0x4c) & SECOND_ON == 0 {
            return;
        }
        for (i, line) in lines.iter().enumerate() {
            let end = from + i + 1 == self.size(0x24);
            self.store(1, Format::Yuv420, line, end, bus);
        }
    }

    /// Puts out the lines for which the input is there.
    fn put_out(&mut self, bus: &mut Bus) {
        let Some(format) = Format::output(self.reg(0) >> 8 & 7) else {
            self.y = self.size(0xc);
            return;
        };
        let (in_h, out_h) = (self.size(0x24), self.size(0xc));
        while self.y < out_h && !self.paused {
            let (row, below, part) = self.source(self.y);
            if row < in_h && below >= self.first + self.lines.len() {
                break;
            }
            let line = self.line(row, below, part);
            self.store(0, format, &line, self.y + 1 == out_h, bus);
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
        let start = self.set(8) as usize >> 16 & 0x1fff;
        // The input has the kind of colours of its format, and so has the line
        let yuv = self.lines.first().is_none_or(|l| l.yuv);
        let outside = match self.set(4).to_be_bytes() {
            [on, y, cb, cr] if yuv && on & 0x80 != 0 => [y, cb, cr],
            _ if yuv => [0, 128, 128],
            _ => [0; 3],
        };
        let across_step = self.step(0x10, 1 << 16);
        let mut pixels = vec![outside; out_w];
        if row < in_h {
            let a = &self.lines[row - self.first].pixels;
            let b = &self.lines[below - self.first].pixels;
            for (x, p) in pixels.iter_mut().enumerate().skip(start) {
                let at = self.set(0x18) as u64 + (x - start) as u64 * across_step;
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

    /// Puts a line in the buffer in use of output `k`; `end`: the last of the picture.
    fn store(&mut self, k: usize, format: Format, line: &Line, end: bool, bus: &mut Bus) {
        let (addresses, ctrl, all, in_turn) = [
            (0x28, 0x30, self.size(0xc), IN_TURN),
            (0x78, 0x4c, self.size(0x24), SECOND_ON),
        ][k];
        let in_turn = self.reg(ctrl) & in_turn != 0;
        let given = self.reg(ctrl) as usize & 0x1fff;
        let lines = match given {
            n if in_turn && n > 0 => n.min(all),
            _ => all,
        };
        let (which, at) = self.buffers[k];
        let direct = self.frame.is_some();
        // For the image processor's pictures, the address of a buffer is taken when the one before is full: what a
        // program writes at the end of a picture is for the one after the next (seen)
        let to = if direct {
            self.taken[k]
        } else {
            self.reg(addresses + 4 * which)
        };
        if to != NOWHERE {
            if direct {
                self.last_camera_line = Some((bus.step, to));
            }
            for (o, d) in format.write_line(line, at) {
                bus.master_write(to.wrapping_add(o as u32), &d);
            }
        }
        self.buffers[k].1 += 1;
        // GUESS: at the end of the picture, a buffer filled in part counts as full
        if (at + 1 == lines || end) && (in_turn || given > 0) {
            // Without taking turns too: the preview starts like that, and waits for it (*run*)
            self.status |= FULL[k][which];
            // Those of the image processor's pictures go in turn without the bit too (seen)
            let next = which ^ (in_turn || direct) as usize;
            self.buffers[k] = (next, 0);
            self.taken[k] = self.reg(addresses + 4 * next);
            // The image processor does not wait
            self.paused |= k == 0 && in_turn && !self.is_direct();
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
            bus.poke(0x1000, &[128, y].repeat(16 * 8));
            assert_eq!(s.status, 0);
            while !s.advance(100) {}
            s.work(&mut bus);
            assert!(s.pending());
            assert_eq!(
                s.status,
                if part < 3 {
                    PART_USED
                } else {
                    DONE | WITH_DONE
                }
            );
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

    /// The same settings with RGB565 as input never end, as on the camera; 4 in the format does.
    #[test]
    fn takes_no_rgb565() {
        for (format, ends) in [(0, false), (4 << 4, true)] {
            let mut s = scaler((8, 8), (8, 8));
            s.write(0xc8, MEMORY);
            s.write(0, 4 << 8 | format | START);
            assert_eq!(s.advance(1 << 40), ends);
            assert_eq!(s.read(0), Some((4 << 8 | format | START, Model::Modelled)));
        }
    }

    /// Pictures from the image processor go to the two addresses in turn.
    #[test]
    fn direct_pictures_take_turns() {
        let mut bus = bus();
        let mut s = scaler((8, 8), (4, 4));
        s.write(0xc8, 0x2181);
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
            s.picture(vec![line; 8], 100);
            assert_eq!(s.direct(), None);
            while !s.advance(100) {}
            s.work(&mut bus);
            assert_eq!(s.status, full | END_OF_PICTURE);
            assert_eq!(bus.peek(at, 32), WHITE.repeat(16));
            s.write(0x84, !0);
        }
    }

    #[test]
    fn direct_pictures_go_where_it_was_said_a_picture_before() {
        const PLACES: [u32; 5] = [0x4000, 0x4800, 0x5000, 0x5800, 0x6000];
        let mut bus = bus();
        let mut s = scaler((8, 8), (4, 4));
        s.write(0xc8, 0x2181);
        // Not in turn, and yet both addresses are used
        s.write(0x30, 4);
        let set = |s: &mut Scaler, to| [0x28, 0x2c].map(|o| s.write(o, to));
        set(&mut s, PLACES[0]);
        s.write(0, 4 << 8 | START);
        for (i, to) in PLACES[1..].iter().enumerate() {
            let line = Line {
                yuv: true,
                pixels: vec![[255, 128, 128]; 8],
            };
            s.picture(vec![line; 8], 100);
            while !s.advance(100) {}
            s.work(&mut bus);
            set(&mut s, *to);
            let written = PLACES.map(|p| bus.peek(p, 32) == WHITE.repeat(16));
            let last = i.saturating_sub(1);
            assert_eq!(written, [0, 1, 2, 3, 4].map(|n| n <= last), "picture {i}");
        }
    }
}
