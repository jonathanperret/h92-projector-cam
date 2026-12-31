//! CODEC0, 0xD0700000, and CODEC1, 0xD0400000: two copies of a JPEG codec, numbered as in the stock firmware (0x57860).
//! Read
//! in the stock firmware's driver, 0x55CAC to 0x57890, and its interrupt handler, 0x55FC8. The stock firmware does the
//! headers; the
//! block does the compressed data. The register names are the maker's for related chips, which have one such block, JPG,
//! at 0xD0700000. The same facts are in docs/hardware/soc/jpeg.md.
//!
//! +0x0000 P_JPG_QUANT_LUM, +0x0100 P_JPG_QUANT_CHROM: 64 words in row order, divisors as in the file
//! +0x1220 R_JPG_RESTART_MCU_NUM: MCUs between restarts, 0 for none. To compress, +0x1238, R_JPG_PROGRESSIVE, must also
//!    be 7; to decompress the stock firmware leaves that at 0, for files with restarts too (*run*)
//! +0x12C4 R_JPG_HSIZE, +0x12CC R_JPG_VSIZE; +0x12D8 R_JPG_EXTENDED_HSIZE, +0x12E0 R_JPG_EXTENDED_VSIZE: the same rounded
//!    up to whole MCUs, read only
//! +0x2380 +0x2384 +0x2388 R_JPG_Y_FRAME_ADDR, _U_, _V_: pictures, Y or packed pixels, Cb, Cr
//! +0x238C R_JPG_READ_CTRL: bits 23-0 length of an input part; bit 31 says that the input comes in parts, and the
//!    firmware always sets bit 30 with it
//! +0x2390 to +0x239C R_JPG_CLIP_START_X, _START_Y, _WIDTH, _HEIGHT: part of the picture to put out
//! +0x23C0 R_JPG_CTRL: bit 0 compress, bit 1 decompress, bit 3 only a part of the picture, bits 9-4 sampling, bit 7
//!    pixels in GP420, format 6 of the scalers (see pixels.rs), bits 13 and 26 decoded pixels as Cr Y0 Cb Y1, bit 14
//!    pixels to compress in the same order (GUESS). The start bits stay set when the work is over: the driver takes the
//!    interrupt flags only while one of them is set
//! +0x23C4 R_JPG_VLC_TOTAL_LEN: longest compressed data, +0x23CC R_JPG_VLC_ADDR: their address
//! +0x23D0 bit 18: the pixels to compress are enlarged 1.5 times each way, to the size above; bits 15-0 their width
//!    before (read, 0x55D18 to 0x55DA4). Videos of 1080P are made so, from 960x720
//! +0x23D4 R_JPG_RING_FIFO: 0, or 9, 1, 3, 5, 7: decoded pixels go to a ring of two halves of 16, 32, 64, 128 or 256 lines
//! +0x23DC R_JPG_RESET: bit 4 stop, falls at once (GUESS)
//! +0x23E0 R_JPG_INT_CTRL: interrupt enable, +0x23E4 R_JPG_INT_FLAG: status, write 1 to clear: 0 compressed, 1
//!    decompressed, 2 a half is full (none for the last), 3 an input part is used up, 6 the buffer for compressed data
//!    is full
//! +0x23F4 R_JPG_ENCODE_VLC_CNT: length of the compressed data
//! +0x3000 +0x4000 Huffman tables, see `tables`
use crate::bus::Bus;
use crate::jpeg::{Decoder, Encoder, Huffman, Mcu, NeedInput, Sampling, Tables};
use crate::log::Model;
use crate::pixels::Format;

/// In +0x23D0
const ENLARGE: u32 = 1 << 18;

const COMPRESS: u32 = 1 << 0;
const DECOMPRESS: u32 = 1 << 1;
const CLIP: u32 = 1 << 3;
const PACKED_420: u32 = 1 << 7;
const PAIRS_OUT: u32 = 1 << 13 | 1 << 26;
const IN_PARTS: u32 = 1 << 31;
const PART_LENGTH: u32 = 0xff_ffff;

const COMPRESSED: u32 = 1 << 0;
const DECOMPRESSED: u32 = 1 << 1;
const HALF_FULL: u32 = 1 << 2;
const PART_USED: u32 = 1 << 3;
const OUTPUT_FULL: u32 = 1 << 6;

/// GUESS: pixels per CPU clock cycle. The block takes some time, so that the code sees each stage.
const SPEED: u64 = 1;

pub struct Codec {
    regs: Vec<u32>,
    status: u32,
    job: Job,
    /// The input part that the registers describe has been read
    part_taken: bool,
    /// Clock cycles until the next stage
    wait: u64,
}

enum Job {
    None,
    Compress(Vec<u8>),
    Decompress(Box<Decompress>),
}

struct Decompress {
    decoder: Decoder,
    /// Whole lines of MCUs done, and the MCUs of the next
    lines: usize,
    row: Vec<Mcu>,
    /// Lines put out, and halves of the ring filled
    out: usize,
    halves: usize,
}

impl Default for Codec {
    fn default() -> Self {
        Codec {
            regs: vec![0; 0x4800 / 4],
            status: 0,
            job: Job::None,
            part_taken: false,
            wait: 0,
        }
    }
}

impl Codec {
    fn reg(&self, o: usize) -> u32 {
        self.regs[o / 4]
    }
    fn size(&self) -> (usize, usize) {
        (
            (self.reg(0x12c4) & 0x1fff) as usize,
            (self.reg(0x12cc) & 0x1fff) as usize,
        )
    }
    fn whole_mcus(&self) -> (usize, usize) {
        let ((w, h), (mw, mh)) = (self.size(), self.sampling().mcu());
        (w.next_multiple_of(mw), h.next_multiple_of(mh))
    }

    pub fn read(&self, o: u32) -> Option<(u32, Model)> {
        let v = match o {
            0x12d8 => self.whole_mcus().0 as u32,
            0x12e0 => self.whole_mcus().1 as u32,
            0x23dc => return Some((self.reg(0x23dc) & !0x10, Model::Guess)),
            0x23e4 => self.status,
            0..0x4800 => {
                let known = matches!(o, 0x238c | 0x23c0 | 0x23d0 | 0x23d4 | 0x23e0 | 0x23f4);
                let m = if known {
                    Model::Modelled
                } else {
                    Model::Unmodelled
                };
                return Some((self.reg(o as usize), m));
            }
            _ => return None,
        };
        Some((v, Model::Modelled))
    }

    pub fn write(&mut self, o: u32, v: u32) -> Model {
        let Some(r) = self.regs.get_mut(o as usize / 4) else {
            return Model::Unmodelled;
        };
        let old = std::mem::replace(r, v);
        match o {
            0x23dc if v & 0x10 != 0 => {
                (self.job, self.status) = (Job::None, 0);
                return Model::Guess;
            }
            0x238c => self.part_taken = false,
            0x23e4 => {
                self.status &= !v;
                // Goes on once the full half or the used part is acknowledged
                if let Job::Compress(_) | Job::Decompress(_) = self.job {
                    self.schedule();
                }
            }
            0x23c0 if v & !old & (COMPRESS | DECOMPRESS) != 0 => {
                self.regs[0x23f4 / 4] = 0;
                self.job = Job::Compress(Vec::new());
                if v & DECOMPRESS != 0 {
                    self.job = Job::Decompress(Box::new(Decompress {
                        decoder: Decoder::new(self.tables(), self.sampling(), self.reg(0x1220)),
                        lines: 0,
                        row: Vec::new(),
                        out: 0,
                        halves: 0,
                    }));
                }
                self.schedule();
            }
            0x23c0 if v & (COMPRESS | DECOMPRESS) == 0 => self.job = Job::None,
            0..=0x1fc | 0x1220 | 0x1238 | 0x12c4 | 0x12cc | 0x2380..=0x2388 | 0x2390..=0x239c => {}
            0x23c0..=0x23d4 | 0x23e0 | 0x3000..=0x47fc => {}
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }

    fn schedule(&mut self) {
        let (w, h) = self.size();
        let lines = self.half().unwrap_or(h).min(h);
        self.wait = (w * lines) as u64 / SPEED + 1;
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
        self.status & self.reg(0x23e0) != 0
    }

    /// Lines in a half of the output ring
    fn half(&self) -> Option<usize> {
        match self.reg(0x23d4) & 15 {
            9 => Some(16),
            n @ (1 | 3 | 5 | 7) => Some(32 << (n / 2)),
            _ => None,
        }
    }

    /// The codes come from 0x585B4 to 0x58680, by the factors in the file's header.
    fn sampling(&self) -> Sampling {
        let (y, c) = match self.reg(0x23c0) & 0x370 {
            0x10 => ((2, 1), (1, 1)),
            0x20 => ((2, 2), (1, 1)),
            0x30 => ((4, 1), (1, 1)),
            0x40 => ((1, 1), (0, 0)),
            0x50 => ((1, 2), (1, 1)),
            0x60 => ((1, 4), (1, 1)),
            0x120 => ((2, 2), (2, 1)),
            0x220 => ((2, 2), (1, 2)),
            0x130 => ((4, 1), (2, 1)),
            0x260 => ((1, 4), (1, 2)),
            _ => ((1, 1), (1, 1)),
        };
        Sampling { y, c }
    }

    fn tables(&self) -> Tables {
        let get = |at: usize, n: usize| -> Vec<u32> { self.regs[at / 4..][..n].to_vec() };
        let huffman = |codes: usize, values: usize, n: usize| {
            let short = |o| get(codes + o, 16).try_into().unwrap();
            Huffman {
                mincode: short(0),
                valptr: short(0x40),
                values: get(values, n).iter().map(|v| *v as u8).collect(),
            }
        };
        Tables {
            quant: [get(0, 64), get(0x100, 64)],
            dc: [huffman(0x3000, 0x3080, 16), huffman(0x3100, 0x3180, 16)],
            ac: [huffman(0x3200, 0x4000, 256), huffman(0x3280, 0x4400, 256)],
        }
    }

    /// The next stage. The bus calls it when `advance` says so.
    pub fn work(&mut self, bus: &mut Bus) {
        match std::mem::replace(&mut self.job, Job::None) {
            Job::None => {}
            Job::Compress(data) => self.compress(data, bus),
            Job::Decompress(mut d) => {
                if !self.decompress(&mut d, bus) {
                    self.job = Job::Decompress(d);
                }
            }
        }
    }

    /// True at the end of the picture.
    fn decompress(&mut self, d: &mut Decompress, bus: &mut Bus) -> bool {
        if self.status & HALF_FULL != 0 {
            return false;
        }
        let (width, height) = self.whole_mcus();
        let (mw, mh) = d.decoder.sampling.mcu();
        while d.lines < height {
            while d.row.len() * mw < width {
                match d.decoder.mcu() {
                    Ok(m) => d.row.push(m),
                    Err(NeedInput) => {
                        if self.status & PART_USED != 0 {
                            return false;
                        }
                        let part = self.reg(0x238c);
                        if part & IN_PARTS == 0 {
                            let max = self.reg(0x23c4) as usize & 0x3ff_ffff;
                            d.decoder.input.push(&bus.peek(self.reg(0x23cc), max));
                            d.decoder.input.last = true;
                        } else if part & PART_LENGTH == 0 {
                            d.decoder.input.last = true;
                        } else if !self.part_taken {
                            let len = (part & PART_LENGTH) as usize;
                            d.decoder.input.push(&bus.peek(self.reg(0x23cc), len));
                            self.part_taken = true;
                        } else {
                            self.status |= PART_USED;
                            return false;
                        }
                    }
                }
            }
            self.put_out(d, bus);
            d.row.clear();
            d.lines += mh;
            let full = self.half().map_or(0, |n| d.out / n);
            if full > d.halves && d.lines < height {
                d.halves = full;
                self.status |= HALF_FULL;
                return false;
            }
        }
        self.status |= DECOMPRESSED;
        true
    }

    /// Writes one line of MCUs.
    fn put_out(&self, d: &mut Decompress, bus: &mut Bus) {
        let s = d.decoder.sampling;
        let (mw, mh) = s.mcu();
        let ctrl = self.reg(0x23c0);
        let (all_w, all_h) = self.whole_mcus();
        let clip = |o| self.reg(o) as usize & 0x1fff;
        let (x0, y0, w, h) = if ctrl & CLIP != 0 {
            (clip(0x2390), clip(0x2394), clip(0x2398), clip(0x239c))
        } else {
            (0, 0, all_w, all_h)
        };
        // Component `c` for the pixel (x, y) of this line of MCUs
        let sample = |c: usize, x: usize, y: usize| {
            let (cw, ch) = if c == 0 { s.y } else { s.c };
            if cw == 0 {
                return 128;
            }
            let (x_in, y_in) = (x % mw * cw / s.y.0, y * ch / s.y.1);
            d.row
                .get(x / mw)
                .map_or(0, |m| m.0[c][y_in * 8 * cw + x_in])
        };
        let ring = self.half().map_or(h, |n| 2 * n).max(1);
        for y in 0..mh {
            if !(y0..y0 + h).contains(&(d.lines + y)) {
                continue;
            }
            let at = d.out % ring;
            if ctrl & PAIRS_OUT != 0 {
                // Cr Y0 Cb Y1, as the scalers take it with the stock firmware's setting (seen there)
                let line: Vec<u8> = (x0..x0 + w)
                    .flat_map(|x| [sample(2 - (x & 1), x & !1, y), sample(0, x, y)])
                    .collect();
                bus.master_write(self.reg(0x2380) + (at * 2 * w) as u32, &line);
            } else {
                for c in 0..3 {
                    let (cw, ch) = if c == 0 { s.y } else { s.c };
                    if cw == 0 || y % (s.y.1 / ch) != 0 {
                        continue;
                    }
                    let (dx, dy) = (s.y.0 / cw, s.y.1 / ch);
                    let line: Vec<u8> = (x0..x0 + w).step_by(dx).map(|x| sample(c, x, y)).collect();
                    let to = self.reg(0x2380 + 4 * c) + (at / dy * line.len()) as u32;
                    bus.master_write(to, &line);
                }
            }
            d.out += 1;
        }
    }

    /// NOT DONE: pixels in parts; the stock firmware's own routine for it (0x56E44) has no caller.
    fn compress(&mut self, data: Vec<u8>, bus: &mut Bus) {
        if self.status & OUTPUT_FULL != 0 {
            self.job = Job::Compress(data);
            return;
        }
        let data = if data.is_empty() {
            let d = self.encoded(bus);
            self.regs[0x23f4 / 4] = d.len() as u32;
            d
        } else {
            data
        };
        let room = (self.reg(0x23c4) as usize & 0x3ff_ffff).max(1);
        bus.master_write(self.reg(0x23cc), &data[..data.len().min(room)]);
        if data.len() > room {
            self.job = Job::Compress(data[room..].to_vec());
            self.status |= OUTPUT_FULL;
        } else {
            self.status |= COMPRESSED;
        }
    }

    fn encoded(&self, bus: &mut Bus) -> Vec<u8> {
        let s = self.sampling();
        let (mw, mh) = s.mcu();
        let (w, h) = self.size();
        let format = if self.reg(0x23c0) & PACKED_420 != 0 {
            Format::Yuv420
        } else {
            Format::VYUY
        };
        let (mut from_w, mut from_h) = (w, h);
        if self.reg(0x23d0) & ENLARGE != 0 {
            (from_w, from_h) = ((self.reg(0x23d0) & 0x1fff).max(2) as usize, h * 2 / 3);
        }
        let picture = bus.peek(self.reg(0x2380), format.bytes(from_w, from_h));
        let lines = format.read(&picture, from_w, from_h);
        // GUESS: the nearest pixel, without interpolation
        let pixel = |x: usize, y: usize, c: usize| lines[y * from_h / h].pixels[x * from_w / w][c];
        let restart = if self.reg(0x1238) == 7 {
            self.reg(0x1220)
        } else {
            0
        };
        let mut e = Encoder::new(self.tables(), s, restart);
        for y0 in (0..h).step_by(mh) {
            for x0 in (0..w).step_by(mw) {
                let plane = |c: usize| {
                    let (cw, ch) = if c == 0 { s.y } else { s.c };
                    let mut p = Vec::with_capacity(64 * cw * ch);
                    for y in 0..8 * ch {
                        let y = (y0 + y * s.y.1 / ch).min(h - 1);
                        p.extend(
                            (0..8 * cw).map(|x| pixel((x0 + x * s.y.0 / cw).min(w - 1), y, c)),
                        );
                    }
                    p
                };
                e.mcu(&Mcu([0, 1, 2].map(plane)));
            }
        }
        e.flush();
        // For photos the stock firmware writes a restart marker over the last byte of each strip but the last (read,
        // 0x7BF10):
        // the block adds the end marker, and counts it.
        e.output.extend([0xff, 0xd9]);
        e.output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 64;
    const H: usize = 48;
    const PICTURE: u32 = 0x1000;
    const DATA: u32 = 0x1_0000;
    const RING: u32 = 0x2_0000;

    /// Tables that hold every value the pictures below need, set the way the stock firmware sets them
    fn tables(c: &mut Codec) {
        for i in 0..128 {
            c.write(i / 64 * 0x100 + i % 64 * 4, 4);
        }
        let mut table = |codes: u32, values: u32, counts: [u32; 16], list: Vec<u32>| {
            let (mut code, mut at) = (0, 0);
            for (i, n) in counts.into_iter().enumerate() {
                c.write(codes + 4 * i as u32, code);
                c.write(codes + 0x40 + 4 * i as u32, at);
                code = (code + n) << 1;
                at += n;
            }
            for (i, v) in list.into_iter().enumerate() {
                c.write(values + 4 * i as u32, v);
            }
        };
        let dc = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
        let ac = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125];
        for (codes, values) in [(0x3000, 0x3080), (0x3100, 0x3180)] {
            table(codes, values, dc, (0..12).collect());
        }
        for (codes, values) in [(0x3200, 0x4000), (0x3280, 0x4400)] {
            let runs = (0..16).flat_map(|r| (1..=10).map(move |n| r << 4 | n));
            table(
                codes,
                values,
                ac,
                [0, 0xf0].into_iter().chain(runs).collect(),
            );
        }
        c.write(0x12c4, W as u32);
        c.write(0x12cc, H as u32);
        c.write(0x23e0, !0);
    }

    fn work(c: &mut Codec, bus: &mut Bus) -> u32 {
        while !c.advance(1000) {}
        c.work(bus);
        assert!(c.pending());
        c.read(0x23e4).unwrap().0
    }

    /// As the stock firmware does it: a photo is compressed; then decompressed into a ring of lines, the data given in
    /// parts.
    #[test]
    fn compress_then_decompress_through_a_ring() {
        let mut bus = Bus::new(vec![0; 0x8000], vec![0; 0x100]);
        bus.sdram_at_0 = true;
        let picture: Vec<u8> = (0..W * H * 2)
            .map(|i| {
                let (x, y) = (i / 4 * 2 % W, i / (2 * W));
                (60 + x + 2 * y) as u8
            })
            .collect();
        bus.poke(PICTURE, &picture);

        let mut c = Codec::default();
        tables(&mut c);
        c.write(0x2380, PICTURE);
        c.write(0x23cc, DATA);
        c.write(0x23c4, 0x8000);
        c.write(0x23c0, 0x4000 | 0x10 | COMPRESS);
        assert_eq!(work(&mut c, &mut bus), COMPRESSED);
        let len = c.read(0x23f4).unwrap().0;
        assert!((100..6000).contains(&len), "{len}");

        c.write(0x23dc, 0x10);
        c.write(0x23c0, 0);
        c.write(0x2380, RING);
        c.write(0x23d4, 9);
        c.write(0x238c, 0xc000_0000 | 64);
        c.write(0x23c0, PAIRS_OUT | 0x10 | DECOMPRESS);
        let (mut used, mut got) = (0, Vec::new());
        let half = 16 * 2 * W;
        loop {
            let s = work(&mut c, &mut bus);
            if s & (HALF_FULL | DECOMPRESSED) != 0 {
                let at = RING + (got.len() % (2 * half)) as u32;
                got.extend(bus.peek(at, half));
            }
            if s & DECOMPRESSED != 0 {
                break;
            }
            if s & PART_USED != 0 {
                used += 64;
                c.write(0x23cc, DATA + used);
                c.write(0x238c, 0xc000_0000 | len.saturating_sub(used).min(64));
            }
            c.write(0x23e4, s);
        }
        assert_eq!(got.len(), picture.len());
        for (i, (a, b)) in got.iter().zip(&picture).enumerate() {
            assert!(a.abs_diff(*b) <= 8, "byte {i}: {a} {b}");
        }
    }
}
