//! Filling convex polygons in one colour.
use crate::fixed::{inverse, sqrt};
use crate::{HEIGHT, Pixels, WIDTH};

/// Rows of the 3D view.
pub const ROWS: usize = HEIGHT;

/// Screen point, 1/16 pixel.
pub type P2 = (i32, i32);

/// Fills the bytes from `p` to `end` with the byte that is four times in `colour`.
///
/// The largest pieces the address allows: a store takes as long for a byte as for a word. Volatile, or the compiler makes
/// a call of memset of it, which for the few pixels of most rows takes longer than they do.
///
/// # Safety
/// `p..end` is a part of a picture, or empty with `p <= end`.
#[inline(always)]
unsafe fn fill_bytes(mut p: *mut u8, end: *mut u8, colour: u32) {
    let mut n = end.addr() - p.addr();
    // SAFETY: each write is preceded by the test that so many bytes are left, and goes to an address of its alignment
    unsafe {
        if p.addr() & 1 != 0 && n > 0 {
            p.write_volatile(colour as u8);
            (p, n) = (p.add(1), n - 1);
        }
        if p.addr() & 2 != 0 && n > 1 {
            p.cast::<u16>().write_volatile(colour as u16);
            (p, n) = (p.add(2), n - 2);
        }
        let mut words = p.cast::<u32>();
        while n >= 32 {
            for i in 0..8 {
                words.add(i).write_volatile(colour);
            }
            (words, n) = (words.add(8), n - 32);
        }
        for size in [4, 2, 1] {
            if n & (4 * size) != 0 {
                for i in 0..size {
                    words.add(i).write_volatile(colour);
                }
                words = words.add(size);
            }
        }
        p = words.cast();
        if n & 2 != 0 {
            p.cast::<u16>().write_volatile(colour as u16);
            p = p.add(2);
        }
        if n & 1 != 0 {
            p.write_volatile(colour as u8);
        }
    }
}

/// Fills columns x0..x1 of one row.
#[inline(always)]
pub fn span(buf: &mut Pixels, y: usize, x0: usize, x1: usize, colour: u8) {
    if x0 >= x1 || x1 > WIDTH || y >= HEIGHT {
        return;
    }
    let row = &mut buf[y * WIDTH..][..WIDTH];
    let ends = row[x0..x1].as_mut_ptr_range();
    // SAFETY: the two ends of a part of the picture
    unsafe { fill_bytes(ends.start, ends.end, u32::from(colour) * 0x0101_0101) }
}

/// A rectangle, clipped.
pub fn rect(buf: &mut Pixels, x: i32, y: i32, w: i32, h: i32, colour: u8) {
    let (x0, x1) = (x.clamp(0, WIDTH as i32), (x + w).clamp(0, WIDTH as i32));
    for r in y.max(0)..(y + h).min(HEIGHT as i32) {
        span(buf, r as usize, x0 as usize, x1 as usize, colour);
    }
}

/// A filled circle, clipped.
pub fn disc(buf: &mut Pixels, x: i32, y: i32, r: i32, colour: u8) {
    for dy in -r..=r {
        let w = sqrt(((r * r - dy * dy) * 4) as u64) as i32 / 2;
        if (0..HEIGHT as i32).contains(&(y + dy)) {
            span(
                buf,
                (y + dy) as usize,
                (x - w).clamp(0, 320) as usize,
                (x + w + 1).clamp(0, 320) as usize,
                colour,
            );
        }
    }
}

/// A line one pixel wide.
pub fn line(buf: &mut Pixels, x0: i32, y0: i32, x1: i32, y1: i32, colour: u8) {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let n = dx.abs().max(dy.abs()).max(1);
    let by = inverse(n) as i64;
    let (sx, sy) = (((dx as i64 * by) >> 14) as i32, ((dy as i64 * by) >> 14) as i32);
    let (mut x, mut y) = ((x0 << 16) + 0x8000, (y0 << 16) + 0x8000);
    for _ in 0..=n {
        let (px, py) = (x >> 16, y >> 16);
        if (px as u32) < WIDTH as u32 && (py as u32) < HEIGHT as u32 {
            buf[py as usize * WIDTH + px as usize] = colour;
        }
        x += sx;
        y += sy;
    }
}

/// The two borders of the polygon being filled, one entry per row. Kept between calls so that it is not cleared.
pub struct Raster {
    down: [i16; HEIGHT],
    up: [i16; HEIGHT],
    /// Figures for the last picture.
    pub polygons: u32,
}

impl Default for Raster {
    fn default() -> Self {
        Self::new()
    }
}
impl Raster {
    pub const fn new() -> Self {
        Raster {
            down: [0; HEIGHT],
            up: [0; HEIGHT],
            polygons: 0,
        }
    }

    /// Twice the area with its sign: positive when the corners go clockwise on the screen.
    #[inline]
    pub fn winding(p: &[P2]) -> i64 {
        let (a, b, c) = (p[0], p[1], p[2]);
        let w = (b.0 - a.0) as i64 * (c.1 - a.1) as i64 - (b.1 - a.1) as i64 * (c.0 - a.0) as i64;
        if w != 0 || p.len() < 4 {
            return w;
        }
        let d = p[3];
        (c.0 - a.0) as i64 * (d.1 - a.1) as i64 - (c.1 - a.1) as i64 * (d.0 - a.0) as i64
    }

    /// Fills a convex polygon. `sparse`: every second pixel only, for light and glass.
    pub fn fill(&mut self, buf: &mut Pixels, p: &[P2], colour: u8, sparse: bool) {
        let (mut lo, mut hi, mut l, mut r) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        for v in p {
            lo = lo.min(v.1);
            hi = hi.max(v.1);
            l = l.min(v.0);
            r = r.max(v.0);
        }
        // a row belongs to the polygon if its middle does
        let (top, bottom) = (((lo + 7) >> 4).max(0), ((hi + 7) >> 4).min(ROWS as i32));
        if top >= bottom || r <= 0 || l >= WIDTH as i32 * 16 {
            return;
        }
        self.polygons += 1;
        // going round a convex polygon, the edges that go down make one border and those that go up the other
        let mut a = p[p.len() - 1];
        for &b in p {
            if a.1 < b.1 {
                edge(&mut self.down, a, b, top, bottom);
            } else if a.1 > b.1 {
                edge(&mut self.up, b, a, top, bottom);
            }
            a = b;
        }
        let rows = top as usize..bottom as usize;
        let borders = self.down[rows.clone()].iter().zip(&self.up[rows.clone()]);
        // The columns from the first to before the second, clipped
        let columns = |(&d, &u): (&i16, &i16)| {
            let (x0, x1) = if d < u { (d, u) } else { (u, d) };
            (i32::from(x0).max(0), i32::from(x1).min(WIDTH as i32))
        };
        if sparse {
            for (y, border) in rows.zip(borders) {
                let (x0, x1) = columns(border);
                for x in (x0 + ((x0 + y as i32) & 1)..x1).step_by(2) {
                    buf[y * WIDTH + x as usize] = colour;
                }
            }
            return;
        }
        let bytes = u32::from(colour) * 0x0101_0101;
        let mut row = buf[rows.start * WIDTH..rows.end * WIDTH].as_mut_ptr();
        for border in borders {
            let (x0, x1) = columns(border);
            if x0 < x1 {
                // SAFETY: `row` is the start of a row of the picture, and 0 <= x0 < x1 <= WIDTH, its length
                unsafe { fill_bytes(row.add(x0 as usize), row.add(x1 as usize), bytes) }
            }
            row = row.wrapping_add(WIDTH);
        }
    }
}

/// Where the line from a down to b crosses the middles of the rows.
fn edge(side: &mut [i16; HEIGHT], a: P2, b: P2, top: i32, bottom: i32) {
    let (y0, y1) = (((a.1 + 7) >> 4).max(top), ((b.1 + 7) >> 4).min(bottom));
    if y0 >= y1 {
        return;
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let down = y0 * 16 + 8 - a.1; // from a to the middle of the first row, 1/16 pixel
    let rows = &mut side[y0 as usize..y1 as usize];
    if a.0.abs() < 0x4000 && b.0.abs() < 0x4000 && dx.abs() < 0x7fff && dy >= 16 {
        // position and slope in 1/65536 pixel, slope per row
        let slope = ((dx as i64 * inverse(dy) as i64) >> 14) as i32;
        let mut x = ((a.0 << 12) + 0x7fff) + (((slope >> 4) * down) + (((slope & 15) * down) >> 4));
        for p in rows {
            *p = (x >> 16) as i16;
            x = x.wrapping_add(slope);
        }
    } else {
        let slope = ((dx as i64) << 16) / dy as i64;
        let mut x = ((a.0 as i64) << 12) + ((slope * down as i64) >> 4) + 0x7fff;
        for p in rows {
            *p = (x >> 16).clamp(-20_000, 20_000) as i16;
            x += slope;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Picture;
    #[test]
    fn spans_of_all_lengths_and_places() {
        let mut b = Box::new(Picture([0; WIDTH * HEIGHT]));
        for x0 in 0..9 {
            for x1 in x0..90 {
                b.0.fill(0);
                span(&mut b.0, 1, x0, x1, 7);
                for (x, &p) in b.0[WIDTH..2 * WIDTH].iter().enumerate() {
                    assert_eq!(p == 7, (x0..x1).contains(&x), "{x0} to {x1}, at {x}");
                }
                assert!(b.0[..WIDTH].iter().chain(&b.0[2 * WIDTH..]).all(|&p| p == 0));
            }
        }
    }
    #[test]
    fn a_square_beyond_the_edges() {
        let mut b = Box::new(Picture([0; WIDTH * HEIGHT]));
        let corners = [(-160, -160), (160, -160), (160, 160), (-160, 160)];
        Raster::new().fill(&mut b.0, &corners, 7, false);
        assert_eq!(b.0.iter().filter(|&&p| p == 7).count(), 100);
        assert!(b.0[9 * WIDTH + 9] == 7 && b.0[10 * WIDTH] == 0 && b.0[10] == 0);
    }
}
