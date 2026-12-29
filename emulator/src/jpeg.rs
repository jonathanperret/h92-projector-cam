//! Baseline JPEG, one MCU at a time: the arithmetic of the codec blocks (periph/codec.rs), without headers. The
//! firmware reads and writes the headers itself and gives the hardware the tables.
use std::f32::consts::PI;

/// Zigzag position -> row order
#[rustfmt::skip]
pub const ZIGZAG: [u8; 64] = [
     0,  1,  8, 16,  9,  2,  3, 10, 17, 24, 32, 25, 18, 11,  4,  5,
    12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13,  6,  7, 14, 21, 28,
    35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51,
    58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// One Huffman table in the form the hardware takes: by code length - 1, the first code and where its values start.
#[derive(Clone, Default)]
pub struct Huffman {
    pub mincode: [u32; 16],
    pub valptr: [u32; 16],
    pub values: Vec<u8>,
}

impl Huffman {
    fn count(&self, i: usize) -> u32 {
        let next = self.valptr.get(i + 1).copied();
        next.unwrap_or(self.values.len() as u32)
            .saturating_sub(self.valptr[i])
    }
    /// (code, length) by value, for the encoder
    fn codes(&self) -> Vec<(u32, u32)> {
        let mut c = vec![(0, 0); 256];
        for i in 0..16 {
            for k in 0..self.count(i) {
                if let Some(v) = self.values.get((self.valptr[i] + k) as usize) {
                    if c[*v as usize].1 == 0 {
                        c[*v as usize] = (self.mincode[i] + k, i as u32 + 1);
                    }
                }
            }
        }
        c
    }
}

/// Tables for luminance and chrominance
#[derive(Clone, Default)]
pub struct Tables {
    /// In row order
    pub quant: [Vec<u32>; 2],
    pub dc: [Huffman; 2],
    pub ac: [Huffman; 2],
}

/// How the picture is cut into MCUs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sampling {
    /// Luminance blocks per MCU, across and down
    pub y: (usize, usize),
    /// Blocks per MCU of Cb, and of Cr; none for a grey picture
    pub c: (usize, usize),
}

impl Sampling {
    fn blocks(&self) -> usize {
        self.y.0 * self.y.1 + 2 * self.c.0 * self.c.1
    }
    /// Which component (0 luminance, 1 Cb, 2 Cr), its blocks across, and where in it the block is, in samples
    fn place(&self, block: usize) -> (usize, usize, usize, usize) {
        let (y, c) = (self.y.0 * self.y.1, self.c.0 * self.c.1);
        let (component, i, across) = if block < y {
            (0, block, self.y.0)
        } else {
            (1 + (block - y) / c, (block - y) % c, self.c.0)
        };
        (component, across, i % across * 8, i / across * 8)
    }
    /// Size of an MCU in pixels
    pub fn mcu(&self) -> (usize, usize) {
        (8 * self.y.0, 8 * self.y.1)
    }
}

/// The samples of one MCU: luminance, Cb, Cr, each `8 *` its blocks across wide.
#[derive(Clone, Default)]
pub struct Mcu(pub [Vec<u8>; 3]);

/// The bits ended in the middle of an MCU.
#[derive(Debug, PartialEq, Eq)]
pub struct NeedInput;

/// Compressed data, given in parts
#[derive(Clone, Default)]
pub struct Input {
    data: Vec<u8>,
    pos: usize,
    bits: u32,
    count: u32,
    /// No more parts will come: zeros follow
    pub last: bool,
}

impl Input {
    pub fn push(&mut self, part: &[u8]) {
        self.data.drain(..self.pos);
        self.pos = 0;
        self.data.extend_from_slice(part);
    }

    fn bit(&mut self) -> Result<u32, NeedInput> {
        if self.count == 0 {
            self.bits = match self.data[self.pos..] {
                [0xff, 0, ..] => {
                    self.pos += 2;
                    0xff
                }
                // A marker: the data before it is over
                [0xff, _, ..] => 0,
                [b, ..] if b != 0xff => {
                    self.pos += 1;
                    b as u32
                }
                _ if self.last => 0,
                _ => return Err(NeedInput),
            };
            self.count = 8;
        }
        self.count -= 1;
        Ok(self.bits >> self.count & 1)
    }

    fn receive(&mut self, n: u32) -> Result<i32, NeedInput> {
        let mut v = 0;
        for _ in 0..n {
            v = v << 1 | self.bit()? as i32;
        }
        Ok(if n > 0 && v < 1 << (n - 1) {
            v - (1 << n) + 1
        } else {
            v
        })
    }

    fn symbol(&mut self, t: &Huffman) -> Result<u8, NeedInput> {
        let mut code = 0;
        for i in 0..16 {
            code = code << 1 | self.bit()?;
            let k = code.wrapping_sub(t.mincode[i]);
            if k < t.count(i) {
                return Ok(t.values[(t.valptr[i] + k) as usize]);
            }
        }
        Ok(0) // not a code of this table
    }

    /// Goes past the next restart marker.
    fn restart(&mut self) -> Result<(), NeedInput> {
        self.count = 0;
        while let Some(i) = self.data[self.pos..].iter().position(|b| *b == 0xff) {
            match self.data.get(self.pos + i + 1) {
                Some(0xd0..=0xd7) => {
                    self.pos += i + 2;
                    return Ok(());
                }
                Some(0xd9) => return Ok(()),
                Some(_) => self.pos += i + 1,
                None => break,
            }
        }
        if self.last {
            Ok(())
        } else {
            Err(NeedInput)
        }
    }
}

pub struct Decoder {
    pub tables: Tables,
    pub sampling: Sampling,
    /// MCUs between restart markers, 0 if there are none
    pub restart: u32,
    pub input: Input,
    dc: [i32; 3],
    count: u32,
    cos: Cosines,
}

impl Decoder {
    pub fn new(tables: Tables, sampling: Sampling, restart: u32) -> Self {
        Decoder {
            tables,
            sampling,
            restart,
            input: Input::default(),
            dc: [0; 3],
            count: 0,
            cos: cosines(),
        }
    }

    /// The next MCU. Without enough input nothing changes: call again after `input.push`.
    pub fn mcu(&mut self) -> Result<Mcu, NeedInput> {
        let before = (
            self.input.pos,
            self.input.bits,
            self.input.count,
            self.dc,
            self.count,
        );
        let r = self.try_mcu();
        if r.is_err() {
            let i = &mut self.input;
            (i.pos, i.bits, i.count, self.dc, self.count) = before;
        }
        r
    }

    fn try_mcu(&mut self) -> Result<Mcu, NeedInput> {
        if self.restart != 0 && self.count == self.restart {
            self.input.restart()?;
            self.dc = [0; 3];
            self.count = 0;
        }
        self.count += 1;
        let s = self.sampling;
        let c = 64 * s.c.0 * s.c.1;
        let mut m = Mcu([vec![0; 64 * s.y.0 * s.y.1], vec![0; c], vec![0; c]]);
        for b in 0..s.blocks() {
            let (c, across, x, y) = s.place(b);
            let block = self.block(c)?;
            for (i, row) in inverse(&self.cos, &block).chunks(8).enumerate() {
                m.0[c][(y + i) * 8 * across + x..][..8].copy_from_slice(row);
            }
        }
        Ok(m)
    }

    fn block(&mut self, c: usize) -> Result<[i32; 64], NeedInput> {
        let t = (c > 0) as usize;
        let q = &self.tables.quant[t];
        let mut out = [0; 64];
        let n = self.input.symbol(&self.tables.dc[t])? as u32 & 15;
        self.dc[c] += self.input.receive(n)?;
        out[0] = self.dc[c] * q[0] as i32;
        let mut k = 1;
        while k < 64 {
            let s = self.input.symbol(&self.tables.ac[t])?;
            let n = s as u32 & 15;
            if n == 0 && s != 0xf0 {
                break;
            }
            k += s as usize >> 4;
            let v = self.input.receive(n)?;
            if k < 64 {
                let at = ZIGZAG[k] as usize;
                out[at] = v * q[at] as i32;
            }
            k += 1;
        }
        Ok(out)
    }
}

pub struct Encoder {
    tables: Tables,
    sampling: Sampling,
    restart: u32,
    codes: [(Codes, Codes); 2],
    dc: [i32; 3],
    count: u32,
    cos: Cosines,
    bits: u32,
    free: u32,
    pub output: Vec<u8>,
}
type Codes = Vec<(u32, u32)>;

impl Encoder {
    pub fn new(tables: Tables, sampling: Sampling, restart: u32) -> Self {
        let codes = [0, 1].map(|i| (tables.dc[i].codes(), tables.ac[i].codes()));
        Encoder {
            tables,
            sampling,
            restart,
            codes,
            dc: [0; 3],
            count: 0,
            cos: cosines(),
            bits: 0,
            free: 8,
            output: Vec::new(),
        }
    }

    fn put(&mut self, v: u32, n: u32) {
        for i in (0..n).rev() {
            self.free -= 1;
            self.bits |= (v >> i & 1) << self.free;
            if self.free == 0 {
                self.output.push(self.bits as u8);
                if self.bits == 0xff {
                    self.output.push(0);
                }
                (self.bits, self.free) = (0, 8);
            }
        }
    }

    /// Fills the last byte with ones.
    pub fn flush(&mut self) {
        if self.free < 8 {
            self.put(0xff, self.free);
        }
    }

    pub fn mcu(&mut self, m: &Mcu) {
        if self.restart != 0 && self.count > 0 && self.count.is_multiple_of(self.restart) {
            self.flush();
            let n = self.count / self.restart - 1;
            self.output.extend([0xff, 0xd0 + (n % 8) as u8]);
            self.dc = [0; 3];
        }
        self.count += 1;
        let s = self.sampling;
        for b in 0..s.blocks() {
            let (c, across, x, y) = s.place(b);
            let mut samples = [0; 64];
            for (i, row) in samples.chunks_mut(8).enumerate() {
                row.copy_from_slice(&m.0[c][(y + i) * 8 * across + x..][..8]);
            }
            self.block(c, &samples);
        }
    }

    fn block(&mut self, c: usize, samples: &[u8; 64]) {
        let t = (c > 0) as usize;
        let f = forward(&self.cos, samples);
        let q = &self.tables.quant[t];
        let level = |i: usize| (f[i] / q[i].max(1) as f32).round() as i32;
        let size = |v: i32| 32 - v.unsigned_abs().leading_zeros();
        // Negative numbers are sent as their value - 1, low bits only
        let bits = |v: i32, n: u32| (if v < 0 { v - 1 } else { v }) as u32 & ((1 << n) - 1);
        let levels: Vec<i32> = ZIGZAG.iter().map(|i| level(*i as usize)).collect();

        let d = levels[0] - self.dc[c];
        self.dc[c] = levels[0];
        let n = size(d);
        let (code, len) = self.codes[t].0[n as usize];
        self.put(code, len);
        self.put(bits(d, n), n);
        let mut run = 0;
        for v in &levels[1..] {
            if *v == 0 {
                run += 1;
                continue;
            }
            while run > 15 {
                let (code, len) = self.codes[t].1[0xf0];
                self.put(code, len);
                run -= 16;
            }
            let v = (*v).clamp(-1023, 1023);
            let n = size(v);
            let (code, len) = self.codes[t].1[run << 4 | n as usize];
            self.put(code, len);
            self.put(bits(v, n), n);
            run = 0;
        }
        if run > 0 {
            let (code, len) = self.codes[t].1[0];
            self.put(code, len);
        }
    }
}

/// `[sample][frequency]`
type Cosines = [[f32; 8]; 8];

fn cosines() -> Cosines {
    let mut t = [[0.0; 8]; 8];
    for (x, row) in t.iter_mut().enumerate() {
        for (u, c) in row.iter_mut().enumerate() {
            let scale = if u == 0 { 0.125f32.sqrt() } else { 0.5 };
            *c = scale * ((2 * x + 1) as f32 * u as f32 * PI / 16.0).cos();
        }
    }
    t
}

fn inverse(t: &Cosines, f: &[i32; 64]) -> [u8; 64] {
    let mut mid = [0f32; 64];
    for v in 0..8 {
        for u in 0..8 {
            let c = f[v * 8 + u];
            if c != 0 {
                for x in 0..8 {
                    mid[v * 8 + x] += c as f32 * t[x][u];
                }
            }
        }
    }
    let mut out = [0; 64];
    for y in 0..8 {
        let mut row = [128f32; 8];
        for v in 0..8 {
            for x in 0..8 {
                row[x] += mid[v * 8 + x] * t[y][v];
            }
        }
        for x in 0..8 {
            out[y * 8 + x] = row[x].round() as u8; // `as` limits it to 0..=255
        }
    }
    out
}

fn forward(t: &Cosines, s: &[u8; 64]) -> [f32; 64] {
    let mut mid = [0f32; 64];
    for y in 0..8 {
        for u in 0..8 {
            mid[y * 8 + u] = (0..8)
                .map(|x| (s[y * 8 + x] as f32 - 128.0) * t[x][u])
                .sum();
        }
    }
    let mut out = [0f32; 64];
    for v in 0..8 {
        for u in 0..8 {
            out[v * 8 + u] = (0..8).map(|y| mid[y * 8 + u] * t[y][v]).sum();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From the number of codes of each length, as in a JPEG file
    fn huffman(counts: [u32; 16], values: Vec<u8>) -> Huffman {
        let mut h = Huffman::default();
        let (mut code, mut at) = (0, 0);
        for (i, n) in counts.into_iter().enumerate() {
            (h.mincode[i], h.valptr[i]) = (code, at);
            code = (code + n) << 1;
            at += n;
        }
        assert_eq!(at as usize, values.len());
        h.values = values;
        h
    }

    fn tables() -> Tables {
        let dc = huffman(
            [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
            (0..12).collect(),
        );
        let runs = (0..16).flat_map(|r| (1..=10).map(move |n| r << 4 | n));
        let ac = huffman(
            [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125],
            [0, 0xf0].into_iter().chain(runs).collect(),
        );
        Tables {
            quant: [vec![2; 64], vec![3; 64]],
            dc: [dc.clone(), dc],
            ac: [ac.clone(), ac],
        }
    }

    #[test]
    fn every_code_comes_back() {
        for t in [&tables().dc[0], &tables().ac[1]] {
            let codes = t.codes();
            for v in &t.values {
                let (code, len) = codes[*v as usize];
                assert!(len > 0);
                let bits = (code << (32 - len)).to_be_bytes();
                let mut i = Input::default();
                i.push(
                    &bits
                        .iter()
                        .flat_map(|b| if *b == 255 { vec![255, 0] } else { vec![*b] })
                        .collect::<Vec<_>>(),
                );
                assert_eq!(i.symbol(t), Ok(*v));
            }
        }
    }

    fn picture(s: Sampling, n: usize) -> Vec<Mcu> {
        (0..n)
            .map(|k| {
                let plane = |c: usize, (w, h): (usize, usize)| {
                    (0..64 * w * h)
                        .map(|i| (128.0 + 90.0 * ((i + 7 * k + 31 * c) as f32 / 23.0).sin()) as u8)
                        .collect()
                };
                Mcu([plane(0, s.y), plane(1, s.c), plane(2, s.c)])
            })
            .collect()
    }

    /// Encoded, then decoded with the input in small parts, a picture is nearly the same.
    #[test]
    fn encode_then_decode() {
        for (y, c) in [
            ((1, 1), (1, 1)),
            ((2, 1), (1, 1)),
            ((2, 2), (1, 1)),
            ((2, 2), (1, 2)),
            ((1, 1), (0, 0)),
        ] {
            for restart in [0, 3] {
                let s = Sampling { y, c };
                let before = picture(s, 20);
                let mut e = Encoder::new(tables(), s, restart);
                before.iter().for_each(|m| e.mcu(m));
                e.flush();
                let mut d = Decoder::new(tables(), s, restart);
                let mut parts = e.output.chunks(50);
                for (i, m) in before.iter().enumerate() {
                    let got = loop {
                        match d.mcu() {
                            Ok(m) => break m,
                            Err(NeedInput) => match parts.next() {
                                Some(p) => d.input.push(p),
                                None => d.input.last = true,
                            },
                        }
                    };
                    for (a, b) in got.0.iter().flatten().zip(m.0.iter().flatten()) {
                        assert!(a.abs_diff(*b) <= 12, "{s:?} MCU {i}: {a} {b}");
                    }
                }
            }
        }
    }
}
