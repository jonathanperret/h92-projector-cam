//! Pixel formats in memory, as the scalers number them, and lines of pixels to work on.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Rgb565,
    /// Y0 Cb Y1 Cr
    Yuyv,
    /// 1.5 bytes per pixel, three lines of bytes for two of pixels: the luminance of the first, the chrominance of
    /// both, the luminance of the second. Read in the stock firmware's date stamp, 0x6BC8, and crop, 0x26878.
    /// GUESS: Cb comes before Cr
    Yuv420,
}

impl Format {
    /// The input and output numbers differ: with input 4 as YUYV and output 4 as RGB565, JPEG pictures come out right
    /// (*run*).
    /// The preview's frames, written with output 6, are read back with input 4 and `packing` 6.
    pub fn input(code: u32, packing: u32) -> Option<Self> {
        Some(match (code, packing) {
            (0, _) => Format::Rgb565,
            (4, 0) => Format::Yuyv,
            (4, 6) => Format::Yuv420,
            _ => return None,
        })
    }
    pub fn output(code: u32) -> Option<Self> {
        Some(match code {
            0 => Format::Yuyv,
            4 => Format::Rgb565,
            6 => Format::Yuv420,
            _ => return None,
        })
    }
    fn is_yuv(self) -> bool {
        self != Format::Rgb565
    }
    /// Bytes of `n` lines
    pub fn bytes(self, width: usize, n: usize) -> usize {
        if self == Format::Yuv420 {
            width * n + width * n.div_ceil(2)
        } else {
            2 * width * n
        }
    }

    /// The lines of a buffer
    pub fn read(self, d: &[u8], width: usize, lines: usize) -> Vec<Line> {
        (0..lines)
            .map(|y| Line {
                yuv: self.is_yuv(),
                pixels: self.read_line(d, width, y),
            })
            .collect()
    }

    fn read_line(self, d: &[u8], width: usize, y: usize) -> Vec<[u8; 3]> {
        if self == Format::Yuv420 {
            let (at, colours) = packed_420(width, y);
            let c = &d[colours..];
            return (0..width)
                .map(|x| [d[at + x], c[x & !1], c[x | 1]])
                .collect();
        }
        let d = &d[2 * width * y..][..2 * width];
        (0..width)
            .map(|x| {
                if self.is_yuv() {
                    let pair = &d[4 * (x / 2)..];
                    return [d[2 * x], pair[1], pair.get(3).copied().unwrap_or(128)];
                }
                let v = u16::from_le_bytes([d[2 * x], d[2 * x + 1]]);
                let wide = |v: u16, bits: u32| (v as u32 * 255 / ((1 << bits) - 1)) as u8;
                [wide(v >> 11, 5), wide(v >> 5 & 63, 6), wide(v & 31, 5)]
            })
            .collect()
    }

    /// Line `y` of a buffer: what to write, and at which offset
    pub fn write_line(self, line: &Line, y: usize) -> Vec<(usize, Vec<u8>)> {
        let p = line.converted(self.is_yuv());
        let w = p.len();
        let d = match self {
            Format::Rgb565 => p
                .iter()
                .map(|c| c.map(|v| v as u16))
                .map(|[r, g, b]| (r >> 3) << 11 | (g >> 2) << 5 | b >> 3)
                .flat_map(u16::to_le_bytes)
                .collect(),
            Format::Yuyv => p
                .chunks(2)
                .flat_map(|c| [c[0][0], c[0][1], c[c.len() - 1][0], c[0][2]])
                .take(2 * w)
                .collect(),
            Format::Yuv420 => {
                let (at, colours) = packed_420(w, y);
                let mut out = vec![(at, p.iter().map(|c| c[0]).collect())];
                if y.is_multiple_of(2) {
                    let c = p.chunks(2).flat_map(|c| [c[0][1], c[0][2]]).collect();
                    out.push((colours, c));
                }
                return out;
            }
        };
        vec![(2 * w * y, d)]
    }
}

/// Where the luminance and the chrominance of line `y` start
fn packed_420(width: usize, y: usize) -> (usize, usize) {
    let two = 3 * width * (y / 2);
    (two + 2 * width * (y % 2), two + width)
}

/// Red, green and blue, or Y, Cb and Cr
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub yuv: bool,
    pub pixels: Vec<[u8; 3]>,
}

impl Line {
    fn converted(&self, yuv: bool) -> std::borrow::Cow<'_, [[u8; 3]]> {
        if self.yuv == yuv {
            return (&self.pixels).into();
        }
        let f = if yuv { to_yuv } else { to_rgb };
        self.pixels.iter().map(|c| f(*c)).collect()
    }
}

/// As in a JPEG file (JFIF). GUESS: that the hardware takes the same full range.
fn to_rgb([y, cb, cr]: [u8; 3]) -> [u8; 3] {
    let (y, cb, cr) = (y as i32 * 1024, cb as i32 - 128, cr as i32 - 128);
    let c = |v: i32| ((v + 512) >> 10).clamp(0, 255) as u8;
    [
        c(y + 1436 * cr),
        c(y - 352 * cb - 731 * cr),
        c(y + 1815 * cb),
    ]
}
fn to_yuv([r, g, b]: [u8; 3]) -> [u8; 3] {
    let (r, g, b) = (r as i32, g as i32, b as i32);
    let c = |v: i32| ((v + 512) >> 10).clamp(0, 255) as u8;
    [
        c(306 * r + 601 * g + 117 * b),
        c(-173 * r - 339 * g + 512 * b + 131072),
        c(512 * r - 429 * g - 83 * b + 131072),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_lines_read_back() {
        let colours = [[250, 20, 30], [250, 20, 30], [10, 200, 90], [10, 200, 90]];
        for f in [Format::Rgb565, Format::Yuyv, Format::Yuv420] {
            let line = Line {
                yuv: false,
                pixels: colours.to_vec(),
            };
            let mut d = vec![0; f.bytes(4, 2)];
            for y in 0..2 {
                for (at, b) in f.write_line(&line, y) {
                    d[at..at + b.len()].copy_from_slice(&b);
                }
            }
            for l in f.read(&d, 4, 2) {
                for (a, b) in l
                    .converted(false)
                    .iter()
                    .flatten()
                    .zip(colours.iter().flatten())
                {
                    assert!(a.abs_diff(*b) <= 8, "{f:?} {a} {b}");
                }
            }
        }
    }
}
