//! A picture for the computer, made short: words of 16 bits, low byte first. A word with bit 15 set, `0x8000 | n - 1`, is
//! followed by one pixel that comes `n` times; one without, `n - 1`, by `n` pixels.
use alloc::vec::Vec;

/// At most so many pixels are looked at for one answer: the interrupt must be short.
const AT_ONCE: usize = 8192;

/// Adds pixels from the start of `from` to `to`, `room` bytes at most, an even number of pixels. How many.
pub fn pack(from: &[u16], to: &mut Vec<u8>, room: usize) -> usize {
    let from = &from[..from.len().min(AT_ONCE)];
    let end = to.len() + room;
    let mut done = 0;
    while done < from.len() {
        // A run counts from 4 equal pixels
        let mut n = same(&from[done..]) & !1;
        let equal = n >= 4;
        // Pairs, so that the number stays even
        let words = if equal {
            2
        } else {
            n = 0;
            let most = (end - to.len()).saturating_sub(2) / 2;
            while done + n + 2 <= from.len()
                && n + 2 <= most
                && same(&from[done + n..][..4.min(from.len() - done - n)]) < 4
            {
                n += 2;
            }
            1 + n
        };
        if n == 0 || to.len() + 2 * words > end {
            break;
        }
        let head = (n - 1) as u16 | if equal { 0x8000 } else { 0 };
        to.extend(head.to_le_bytes());
        for p in &from[done..done + if equal { 1 } else { n }] {
            to.extend(p.to_le_bytes());
        }
        done += n;
    }
    done
}

/// How many pixels are the same from the start on
fn same(p: &[u16]) -> usize {
    p.iter().take_while(|q| **q == p[0]).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn unpack(d: &[u8]) -> Vec<u16> {
        let words: Vec<u16> = d.chunks(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        let (mut out, mut i) = (vec![], 0);
        while i < words.len() {
            let n = (words[i] & 0x7FFF) as usize + 1;
            if words[i] & 0x8000 != 0 {
                out.extend(vec![words[i + 1]; n]);
                i += 2;
            } else {
                out.extend(&words[i + 1..][..n]);
                i += 1 + n;
            }
        }
        out
    }
    /// The whole picture, in answers of `room` bytes
    fn all(picture: &[u16], room: usize) -> usize {
        let (mut got, mut answers) = (vec![], 0);
        while got.len() < picture.len() {
            let mut d = vec![];
            let n = pack(&picture[got.len()..], &mut d, room);
            assert!(n > 0 && n % 2 == 0 && d.len() <= room, "{n} pixels, {} bytes", d.len());
            let part = unpack(&d);
            assert_eq!(part.len(), n);
            got.extend(part);
            answers += 1;
        }
        assert!(got == picture);
        answers
    }
    #[test]
    fn every_picture_comes_whole() {
        let mut seed = 1u32;
        let mut random = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            seed >> 16
        };
        let noise: Vec<u16> = (0..76_800).map(|_| random() as u16).collect();
        let mut runs = vec![];
        while runs.len() < 76_800 {
            runs.extend(vec![random() as u16; 1 + random() as usize % 9]);
        }
        runs.truncate(76_800);
        for room in [64, 128, 4096] {
            all(&noise, room);
            all(&runs, room);
        }
        assert_eq!(all(&vec![7; 76_800], 4096), 76_800usize.div_ceil(AT_ONCE));
        // Hardly more than the pixels themselves
        assert_eq!(all(&noise, 4096), 38);
    }
    #[test]
    fn the_last_pixels() {
        for n in (2..40).step_by(2) {
            all(&(0..n).map(|i| i / 5).collect::<Vec<u16>>(), 64);
            all(&vec![9; n as usize], 8);
        }
    }
}
