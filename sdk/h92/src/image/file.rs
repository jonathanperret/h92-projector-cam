//! The headers of a JPEG file: ITU-T T.81, Annex B, and its usual tables, Annex K.
use super::Error;
use alloc::vec::Vec;
use gpcv2247f::jpeg::{Compressed, Huffman, Sampling, Tables, MAX};

/// Zigzag position -> row order
#[rustfmt::skip]
const ZIGZAG: [u8; 64] = [
     0,  1,  8, 16,  9,  2,  3, 10, 17, 24, 32, 25, 18, 11,  4,  5,
    12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13,  6,  7, 14, 21, 28,
    35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51,
    58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

const NO_CODES: Huffman = Huffman {
    counts: &[0; 16],
    values: &[],
};

/// Reads `N` bytes from the front.
fn take<'a, const N: usize>(d: &mut &'a [u8]) -> Result<&'a [u8; N], Error> {
    let (first, rest) = d.split_first_chunk().ok_or(Error::NotAJpeg)?;
    *d = rest;
    Ok(first)
}
fn number(b: &[u8; 2]) -> usize {
    u16::from_be_bytes(*b) as usize
}

/// A component as the frame's header gives it.
#[derive(Clone, Copy, Default)]
struct Component {
    id: u8,
    factors: (u8, u8),
    quantiser: usize,
}

/// Finds the first picture of a file, and all that the codec needs for it.
pub fn parse(file: &[u8]) -> Result<Compressed<'_>, Error> {
    let mut d = file;
    if take(&mut d)? != &[0xFF, 0xD8] {
        return Err(Error::NotAJpeg);
    }
    let mut quantisers: [Option<[u8; 64]>; 4] = [None; 4];
    let mut huffman: [[Option<Huffman>; 4]; 2] = [[None; 4]; 2];
    let mut restart = 0;
    let mut frame: Option<((usize, usize), [Component; 3], usize)> = None;
    loop {
        // A marker, after any number of 0xFF
        if take(&mut d)? != &[0xFF] {
            return Err(Error::NotAJpeg);
        }
        let mut marker = take::<1>(&mut d)?[0];
        while marker == 0xFF {
            marker = take::<1>(&mut d)?[0];
        }
        // Those without a length
        if matches!(marker, 0x01 | 0xD0..=0xD7) {
            continue;
        }
        let len = number(take(&mut d)?).checked_sub(2).ok_or(Error::NotAJpeg)?;
        let (mut s, rest) = d.split_at_checked(len).ok_or(Error::NotAJpeg)?;
        d = rest;
        match marker {
            0xDB => {
                while !s.is_empty() {
                    let [head] = *take(&mut s)?;
                    if head >> 4 != 0 {
                        return Err(Error::NotBaseline);
                    }
                    let mut rows = [0; 64];
                    for (v, at) in take::<64>(&mut s)?.iter().zip(ZIGZAG) {
                        rows[at as usize] = *v;
                    }
                    *quantisers.get_mut(head as usize).ok_or(Error::NotAJpeg)? = Some(rows);
                }
            }
            0xC4 => {
                while !s.is_empty() {
                    let [head] = *take(&mut s)?;
                    let counts = take::<16>(&mut s)?;
                    let n = counts.iter().map(|n| *n as usize).sum();
                    let (values, rest) = s.split_at_checked(n).ok_or(Error::NotAJpeg)?;
                    s = rest;
                    let kind = head as usize >> 4;
                    let table = huffman.get_mut(kind).and_then(|k| k.get_mut(head as usize & 15));
                    if n > [16, 256][kind.min(1)] {
                        return Err(Error::NotAJpeg);
                    }
                    *table.ok_or(Error::NotAJpeg)? = Some(Huffman { counts, values });
                }
            }
            0xDD => restart = number(take(&mut s)?) as u16,
            0xC0 | 0xC1 => {
                let [bits] = *take(&mut s)?;
                if bits != 8 {
                    return Err(Error::NotBaseline);
                }
                let (height, width) = (number(take(&mut s)?), number(take(&mut s)?));
                if !(1..=MAX).contains(&width) || !(1..=MAX).contains(&height) {
                    return Err(Error::Size);
                }
                let n = take::<1>(&mut s)?[0] as usize;
                if n != 1 && n != 3 {
                    return Err(Error::Colours);
                }
                let mut components = [Component::default(); 3];
                for c in &mut components[..n] {
                    let [id, factors, quantiser] = *take(&mut s)?;
                    *c = Component {
                        id,
                        factors: (factors >> 4, factors & 15),
                        quantiser: quantiser as usize,
                    };
                }
                frame = Some(((width, height), components, n));
            }
            0xC2..=0xCF => return Err(Error::NotBaseline),
            0xDA => {
                let ((width, height), components, n) = frame.ok_or(Error::NotAJpeg)?;
                if take::<1>(&mut s)?[0] as usize != n {
                    return Err(Error::Layout);
                }
                let mut tables = Tables {
                    quantiser: [[1; 64]; 2],
                    dc: [NO_CODES; 2],
                    ac: [NO_CODES; 2],
                };
                let mut chosen = [0; 3];
                for (i, c) in components[..n].iter().enumerate() {
                    let [id, choice] = *take(&mut s)?;
                    if id != c.id {
                        return Err(Error::Layout);
                    }
                    chosen[i] = choice;
                    // Cr has the tables of Cb
                    if i == 2 && (choice != chosen[1] || c.quantiser != components[1].quantiser) {
                        return Err(Error::Layout);
                    }
                    let of = |k: usize, n: u8| huffman[k].get(n as usize).copied().flatten().ok_or(Error::NotAJpeg);
                    let k = i.min(1);
                    let quantiser = quantisers.get(c.quantiser).copied().flatten();
                    tables.quantiser[k] = quantiser.ok_or(Error::NotAJpeg)?;
                    tables.dc[k] = of(0, choice >> 4)?;
                    tables.ac[k] = of(1, choice & 15)?;
                }
                let [y, cb, cr] = components.map(|c| c.factors);
                let sampling = match n {
                    1 => Some(Sampling::Grey),
                    _ if cb != cr => None,
                    _ => Sampling::from_factors(y, cb),
                };
                return Ok(Compressed {
                    width,
                    height,
                    sampling: sampling.ok_or(Error::Layout)?,
                    tables,
                    restart,
                    data: d,
                });
            }
            // The end before a picture
            0xD9 => return Err(Error::NotAJpeg),
            _ => {}
        }
    }
}

#[rustfmt::skip]
const LUMINANCE: [u8; 64] = [
    16, 11, 10, 16,  24,  40,  51,  61,
    12, 12, 14, 19,  26,  58,  60,  55,
    14, 13, 16, 24,  40,  57,  69,  56,
    14, 17, 22, 29,  51,  87,  80,  62,
    18, 22, 37, 56,  68, 109, 103,  77,
    24, 35, 55, 64,  81, 104, 113,  92,
    49, 64, 78, 87, 103, 121, 120, 101,
    72, 92, 95, 98, 112, 100, 103,  99,
];
#[rustfmt::skip]
const CHROMINANCE: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99,
    18, 21, 26, 66, 99, 99, 99, 99,
    24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
];

const DC_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const DC: [Huffman; 2] = [
    Huffman {
        counts: &[0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
        values: &DC_VALUES,
    },
    Huffman {
        counts: &[0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0],
        values: &DC_VALUES,
    },
];
#[rustfmt::skip]
const AC: [Huffman; 2] = [
    Huffman {
        counts: &[0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125],
        values: &[
            0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07,
            0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52, 0xD1, 0xF0,
            0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x25, 0x26, 0x27, 0x28,
            0x29, 0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
            0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
            0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
            0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7,
            0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5,
            0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE1, 0xE2,
            0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
            0xF9, 0xFA,
        ],
    },
    Huffman {
        counts: &[0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119],
        values: &[
            0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71,
            0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xA1, 0xB1, 0xC1, 0x09, 0x23, 0x33, 0x52, 0xF0,
            0x15, 0x62, 0x72, 0xD1, 0x0A, 0x16, 0x24, 0x34, 0xE1, 0x25, 0xF1, 0x17, 0x18, 0x19, 0x1A, 0x26,
            0x27, 0x28, 0x29, 0x2A, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
            0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68,
            0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
            0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5,
            0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3,
            0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA,
            0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
            0xF9, 0xFA,
        ],
    },
];

/// The usual quantisers for a quality from 1 to 100, in row order; the formula is that of the IJG's library.
pub fn quantiser(quality: u8) -> [[u8; 64]; 2] {
    let q = quality.clamp(1, 100) as u32;
    let percent = if q < 50 { 5000 / q } else { 200 - 2 * q };
    [LUMINANCE, CHROMINANCE].map(|t| t.map(|v| ((v as u32 * percent + 50) / 100).clamp(1, 255) as u8))
}

pub fn tables(quantiser: &[[u8; 64]; 2]) -> Tables<'static> {
    Tables {
        quantiser: *quantiser,
        dc: DC,
        ac: AC,
    }
}

/// A complete file of compressed data, 4:2:0, made with [`tables`].
pub fn write(width: usize, height: usize, quantiser: &[[u8; 64]; 2], data: &[u8]) -> Result<Vec<u8>, Error> {
    const HEADERS: usize = 700;
    let mut f = Vec::new();
    f.try_reserve_exact(HEADERS + data.len()).map_err(|_| Error::NoMemory)?;
    f.extend([0xFF, 0xD8]);
    let mut segment = |marker: u8, parts: &[&[u8]]| {
        let len = 2 + parts.iter().map(|p| p.len()).sum::<usize>();
        f.extend([0xFF, marker]);
        f.extend((len as u16).to_be_bytes());
        parts.iter().for_each(|p| f.extend_from_slice(p));
    };
    // JFIF 1.1, square pixels
    segment(0xE0, &[b"JFIF\0", &[1, 1, 0, 0, 1, 0, 1, 0, 0]]);
    for (i, q) in quantiser.iter().enumerate() {
        segment(0xDB, &[&[i as u8], &ZIGZAG.map(|at| q[at as usize])]);
    }
    let ([h0, h1], [w0, w1]) = ((height as u16).to_be_bytes(), (width as u16).to_be_bytes());
    segment(0xC0, &[&[8, h0, h1, w0, w1, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]]);
    for (kind, tables) in [DC, AC].iter().enumerate() {
        for (i, t) in tables.iter().enumerate() {
            segment(0xC4, &[&[(kind << 4 | i) as u8], t.counts, t.values]);
        }
    }
    segment(0xDA, &[&[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]]);
    f.extend_from_slice(data);
    f.extend([0xFF, 0xD9]);
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        write(33, 17, &quantiser(85), &[1, 2, 3]).unwrap()
    }
    /// Replaces the first `from` by `to`.
    fn with(from: &[u8], to: &[u8]) -> Vec<u8> {
        let mut f = sample();
        let at = f.windows(from.len()).position(|w| w == from).unwrap();
        f[at..at + to.len()].copy_from_slice(to);
        f
    }
    fn error(file: &[u8]) -> Error {
        parse(file).err().unwrap()
    }

    #[test]
    fn what_is_written_can_be_read() {
        let f = sample();
        let c = parse(&f).unwrap();
        assert_eq!((c.width, c.height, c.sampling), (33, 17, Sampling::Y2x2));
        assert_eq!(c.tables.quantiser, quantiser(85));
        assert_eq!(c.tables.ac[1].values, AC[1].values);
        assert_eq!((c.restart, c.data), (0, &[1, 2, 3, 0xFF, 0xD9][..]));
        for t in DC.iter().chain(&AC) {
            assert_eq!(t.counts.iter().map(|n| *n as usize).sum::<usize>(), t.values.len());
        }
    }
    #[test]
    fn files_that_the_codec_cannot_do() {
        assert_eq!(error(&with(&[0xFF, 0xC0], &[0xFF, 0xC2])), Error::NotBaseline);
        // 12 bits; four components; a width of 0; Cb at half the resolution of Cr
        assert_eq!(error(&with(&[17, 8, 0, 17], &[17, 12])), Error::NotBaseline);
        assert_eq!(error(&with(&[33, 3, 1, 0x22], &[33, 4])), Error::Colours);
        assert_eq!(error(&with(&[0, 33, 3], &[0, 0])), Error::Size);
        assert_eq!(error(&with(&[0x22, 0, 2, 0x11], &[0x22, 0, 2, 0x12])), Error::Layout);
        assert_eq!(error(&with(&[0x22, 0, 2, 0x11], &[0x32])), Error::Layout);
        assert_eq!(error(b"BM"), Error::NotAJpeg);
    }
    /// No length of a file, and no byte changed, makes the parser fail in another way than with an error.
    #[test]
    fn damaged_files() {
        let f = sample();
        for n in 0..f.len() - 5 {
            assert!(parse(&f[..n]).is_err(), "{n}");
        }
        for i in 0..f.len() {
            for v in [0, 1, 0x7F, 0xFF] {
                let mut g = f.clone();
                g[i] = v;
                let _ = parse(&g);
            }
        }
    }
}
