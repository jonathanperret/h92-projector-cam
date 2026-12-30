//! From the values read to the spectrum (pvmp3_dequantize_sample.cpp), and short blocks' lines into the order that the transform takes
//! (pvmp3_reorder.cpp).

use crate::fixed::{Q, ZERO, mul30, q, unit};
use crate::side::{Granule, Scales};
use crate::tables::{BANDS, POWER_THIRD, PRETAB};
use crate::{Header, LINES};

/// 2^(i/4), 30 bits after the point
const FOURTHS: [i32; 4] = [
    q30(1.0),
    q30(1.18920711500272),
    q30(1.41421356237310),
    q30(1.68179283050743),
];
/// 2^(i/3), 29 bits after the point
const THIRDS: [i32; 6] = [
    0,
    q29(1.25992104989487),
    q29(1.58740105196820),
    q29(2.0),
    q29(2.51984209978975),
    q29(3.17480210393640),
];

const fn q30(v: f64) -> i32 {
    (v * (1 << 30) as f64) as i32
}
const fn q29(v: f64) -> i32 {
    (v * (1 << 29) as f64) as i32
}

/// The cube root of 0 to 8206, 26 bits after the point
#[inline(always)]
fn cube_root(v: i32) -> i32 {
    if let Some(root) = POWER_THIRD.get(v as usize) {
        return root >> 1;
    }
    let mut shift = 1;
    while v >> shift > 511 && shift < 5 {
        shift += 1;
    }
    let at = (v >> shift) as usize & 511;
    let (low, high) = (POWER_THIRD[at], POWER_THIRD[at + 1]);
    mul30(
        q(low + ((high - low) >> shift) * (v & ((1 << shift) - 1))),
        THIRDS[shift as usize],
    )
    .0
}

/// Raises the values to the power 4/3 and applies the gain, in quarters of a factor 2.
fn scale(lines: &mut [Q], gain: i32) {
    let fourth = FOURTHS[gain as usize & 3];
    let gain = 12 + (gain >> 2);
    if gain <= -32 {
        lines.fill(ZERO);
        return;
    }
    for v in lines {
        if *v != ZERO {
            let power = mul30(mul30(*v << 16, cube_root(v.0.abs())), fourth);
            *v = if gain < 0 {
                power >> -gain as usize
            } else {
                power << gain as usize
            };
        }
    }
}

/// Lines before `used` are values as read; the others become 0.
pub fn requantize(lines: &mut [Q; LINES], scales: &Scales, g: &Granule, used: usize, header: &Header) {
    let bands = &BANDS[header.table()];
    let mut part = |from: usize, to: usize, gain: i32| {
        if let Some(lines) = lines.get_mut(from..to.min(used)) {
            scale(lines, g.gain - gain);
        }
    };
    let coarse = g.coarse as u32 + 1;
    for band in 0..if !g.short() { 22 } else { header.long_bands(g) } {
        let extra = if g.preflag { PRETAB[band] } else { 0 };
        part(
            bands.long[band] as usize,
            bands.long[band + 1] as usize,
            (scales.long[band] as i32 + extra) << coarse,
        );
    }
    if g.short() {
        for band in if g.mixed { 3 } else { 0 }..13 {
            let (start, width) = (
                bands.short[band] as usize,
                (bands.short[band + 1] - bands.short[band]) as usize,
            );
            for (w, window) in scales.short.iter().enumerate() {
                let from = start * 3 + w * width;
                part(
                    from,
                    from + width,
                    (g.short_gains[w] as i32 * 8) + ((window[band] as i32) << coarse),
                );
            }
        }
    }
    lines[used.min(LINES)..].fill(ZERO);
}

/// Short blocks: the three windows' lines one after the other become triples. Gives how many lines may be other than 0.
pub fn reorder(lines: &mut [Q; LINES], g: &Granule, used: usize, header: &Header) -> usize {
    if !g.short() {
        return used;
    }
    let bands = &BANDS[header.table()];
    let mut copy = [ZERO; 198];
    for band in if g.mixed { 3 } else { 0 }..13 {
        let (from, to) = (bands.short[band] as usize * 3, bands.short[band + 1] as usize * 3);
        let width = (to - from) / 3;
        let copy = &mut copy[..width * 3];
        copy.copy_from_slice(&lines[from..to]);
        for (i, triple) in lines[from..to].as_chunks_mut::<3>().0.iter_mut().enumerate() {
            *triple = [copy[i], copy[i + width], copy[i + 2 * width]];
        }
        if used <= to {
            return to;
        }
    }
    used
}

/// Lines to subbands, rounded as in the original: one less for whole subbands
pub fn subbands(used: usize) -> usize {
    const INVERSE: i32 = (0x7FFF_FFFF as f32 / 18.0 - 1.0) as i32;
    ((((used as i64) << 16) * INVERSE as i64) >> 47) as usize
}

/// Of the butterflies (pvmp3_alias_reduction.cpp)
const KEPT: [i32; 8] = [
    unit(0.85749292571254f32 as f64),
    unit(0.88174199731771f32 as f64),
    unit(0.94962864910273f32 as f64),
    unit(0.98331459249179f32 as f64),
    unit(0.99551781606759f32 as f64),
    unit(0.99916055817815f32 as f64),
    unit(0.99989919524445f32 as f64),
    unit(0.99999315507028f32 as f64),
];
const CROSSED: [i32; 8] = [
    unit(-0.51449575542753f32 as f64),
    unit(-0.47173196856497f32 as f64),
    unit(-0.31337745420390f32 as f64),
    unit(-0.18191319961098f32 as f64),
    unit(-0.09457419252642f32 as f64),
    unit(-0.04096558288530f32 as f64),
    unit(-0.01419856857247f32 as f64),
    unit(-0.00369997467376f32 as f64),
];

/// Butterflies between neighbouring subbands, against aliases. `used` counts subbands.
pub fn alias_reduction(lines: &mut [Q; LINES], g: &Granule, used: usize, header: &Header) {
    use crate::fixed::mul32;
    let turns = match (g.short(), g.mixed) {
        (true, false) => return,
        (true, true) => header.long_subbands(g) - 1,
        _ => (used + 1).min(31),
    };
    for turn in 0..turns {
        let Some(around) = lines[turn * 18 + 10..].first_chunk_mut::<16>() else {
            return;
        };
        for i in 0..8 {
            let (below, above) = (around[7 - i] << 1, around[8 + i] << 1);
            around[7 - i] = mul32(below, KEPT[i]) - mul32(above, CROSSED[i]);
            around[8 + i] = mul32(above, KEPT[i]) + mul32(below, CROSSED[i]);
        }
    }
}
