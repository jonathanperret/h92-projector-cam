//! Joint stereo (pvmp3_stereo_proc.cpp, pvmp3_mpeg2_stereo_proc.cpp).

use crate::fixed::{Q, ZERO, mul31, mul32, unit};
use crate::side::{Granule, Scales};
use crate::tables::{BANDS, Bands};
use crate::{Header, LINES};

const HALF_ROOT: i32 = unit(0.70710678118655);
/// MPEG-1: the left channel's part, by position
const LEFT: [i32; 8] = [
    0,
    unit(0.21132486540519),
    unit(0.36602540378444),
    unit(0.5),
    unit(0.63397459621556),
    unit(0.78867513459481),
    unit(1.0),
    0,
];
/// MPEG-2: 2^(-i/8)
const EIGHTHS: [i32; 8] = [
    unit(1.0),
    unit(0.91700404320467),
    unit(0.84089641525371),
    unit(0.77110541270397),
    unit(0.70710678118655),
    unit(0.64841977732550),
    unit(0.59460355750136),
    unit(0.54525386633263),
];

/// Both channels' lines of a granule, and what the frame says of them
pub struct Stereo<'a> {
    pub left: &'a mut [Q; LINES],
    pub right: &'a mut [Q; LINES],
    pub header: &'a Header,
    /// Of the right channel. MPEG-2 changes the last one
    pub scales: &'a mut Scales,
    /// MPEG-2: the values of `scales` that mean "not for this band"
    pub illegal: &'a mut [u8; 40],
    /// MPEG-2: steps of a quarter, not of half, of a factor 2
    pub fine: bool,
}

impl Stereo<'_> {
    /// `left`'s side information tells the kind of blocks.
    pub fn undo(mut self, g: &Granule, used: usize) {
        if !self.header.intensity() {
            return self.middle_and_side(0, used);
        }
        let bands = &BANDS[self.header.table()];
        if !g.short() {
            return self.long(bands);
        }
        if !g.mixed {
            return (0..3).for_each(|w| self.short(bands, w, 0));
        }
        let last = self.right.iter().rposition(|v| *v != ZERO);
        let long = bands.long[self.header.long_bands(g)] as usize;
        if last.is_some_and(|i| i >= long) {
            (0..3).for_each(|w| self.short(bands, w, 3));
            return self.middle_and_side(0, long);
        }
        // The right channel ends in the long blocks
        let first = match self.header.version {
            // As in the original: a last line that begins a band does not count for it
            0 => bands.long.iter().position(|b| *b as usize >= last.unwrap_or(0)),
            _ => bands.long.iter().position(|b| last.is_none_or(|i| *b as usize > i)),
        };
        let first = first.unwrap_or(22);
        self.middle_and_side(0, bands.long[first] as usize);
        for band in first..self.header.long_bands(g) {
            self.long_band(bands, band);
        }
        for w in 0..3 {
            self.end_short(w, 0);
            (3..13).for_each(|band| self.short_band(bands, w, band));
        }
    }
    /// Intensity stereo from the band after the right channel's last value on
    fn long(&mut self, bands: &Bands) {
        let first = match self.right.iter().rposition(|v| *v != ZERO) {
            Some(last) => bands.long.iter().position(|b| *b as usize > last).unwrap_or(22),
            None => 0,
        };
        // The last band has no scale factor of its own: it takes the one before, if that is a position
        if first < 21 {
            self.scales.long[21] = self.scales.long[20];
            self.illegal[21] = self.illegal[20];
        } else {
            self.scales.long[21] = 0;
            self.illegal[21] = 1;
        }
        self.middle_and_side(0, bands.long[first] as usize);
        (first..22).for_each(|band| self.long_band(bands, band));
    }
    fn long_band(&mut self, bands: &Bands, band: usize) {
        self.band(
            self.scales.long[band],
            self.illegal[band],
            bands.long[band] as usize,
            bands.long[band + 1] as usize,
        );
    }
    /// The same for one window of short blocks, from band `low` on
    fn short(&mut self, bands: &Bands, w: usize, low: usize) {
        let place = |band: usize| short_place(bands, w, band);
        let ends = |band: &usize| self.right[place(*band).0..place(*band).1].iter().any(|v| *v != ZERO);
        let first = (low..13).rev().find(ends).map_or(low, |band| band + 1);
        self.end_short(w, first);
        for band in low..first {
            self.middle_and_side(place(band).0, place(band).1);
        }
        (first..13).for_each(|band| self.short_band(bands, w, band));
    }
    fn end_short(&mut self, w: usize, first: usize) {
        if self.header.version != 0 {
            (self.scales.short[w][12], self.illegal[36 + w]) = if first < 12 {
                (self.scales.short[w][11], self.illegal[33 + w])
            } else {
                (0, 1)
            };
        }
    }
    fn short_band(&mut self, bands: &Bands, w: usize, band: usize) {
        let (from, to) = short_place(bands, w, band);
        self.band(self.scales.short[w][band], self.illegal[band * 3 + w], from, to);
    }
    fn band(&mut self, position: u8, illegal: u8, from: usize, to: usize) {
        if self.header.version == 0 {
            if position != 7 {
                return self.intensity(position, from, to);
            }
        } else if position != illegal {
            return self.intensity_mpeg2(position, from, to);
        }
        self.middle_and_side(from, to);
    }
    fn lines(&mut self, from: usize, to: usize) -> impl Iterator<Item = (&mut Q, &mut Q)> {
        self.left[from..to].iter_mut().zip(&mut self.right[from..to])
    }
    /// If the frame has it
    fn middle_and_side(&mut self, from: usize, to: usize) {
        if self.header.middle_and_side() {
            for (l, r) in self.lines(from, to) {
                let (middle, side) = (*l << 1, *r << 1);
                *l = mul32(middle + side, HALF_ROOT);
                *r = mul32(middle - side, HALF_ROOT);
            }
        }
    }
    fn intensity(&mut self, position: u8, from: usize, to: usize) {
        let part = LEFT[position as usize & 7];
        for (l, r) in self.lines(from, to) {
            let left = mul31(*l, part);
            *r = *l - left;
            *l = left;
        }
    }
    fn intensity_mpeg2(&mut self, position: u8, from: usize, to: usize) {
        let position = position as usize;
        let factor = |n: usize| {
            if self.fine {
                EIGHTHS[n % 8] >> (n / 8)
            } else {
                EIGHTHS[n % 4 * 2] >> (n / 4)
            }
        };
        let (odd, even) = (factor(position + 1), factor(position));
        for (l, r) in self.lines(from, to) {
            if position == 0 {
                *r = *l;
            } else if position & 1 != 0 {
                *r = *l;
                *l = mul31(*l, odd);
            } else {
                *r = mul31(*l, even);
            }
        }
    }
}

/// The lines of a window's band
fn short_place(bands: &Bands, w: usize, band: usize) -> (usize, usize) {
    let (start, end) = (bands.short[band] as usize, bands.short[band + 1] as usize);
    let from = start * 3 + w * (end - start);
    (from, from + end - start)
}
