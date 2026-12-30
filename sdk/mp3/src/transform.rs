//! From a subband's lines to its samples in time: the inverse MDCT with its windows and overlap (pvmp3_imdct_synth.cpp, pvmp3_mdct_18.cpp,
//! pvmp3_mdct_6.cpp, pvmp3_dct_9.cpp, pvmp3_dct_6.cpp).

use crate::LINES;
use crate::fixed::{Q, ZERO, fix, mul27, mul28, mul29, mul30, mul31, mul32, round};

const fn window(v: [f32; 36]) -> [i32; 36] {
    let (mut out, mut i) = ([0; 36], 0);
    while i < 36 {
        out[i] = fix(v[i], 31);
        i += 1;
    }
    out
}

// The first six are doubled, and some signs changed, to suit `long`
#[rustfmt::skip]
static NORMAL: [i32; 36] = window([
    0.08723877473068, 0.26105238444010, 0.43287922787620, 0.60141159900854, 0.76536686473018, 0.92349722647006,
    0.53729960834682, 0.60876142900872, 0.67559020761566, -0.73727733681012, -0.79335334029124, 0.84339144581289,
    0.88701083317822, 0.92387953251129, -0.95371695074823, -0.97629600711993, -0.99144486137381, -0.99904822158186,
    0.99904822158186, 0.99144486137381, 0.97629600711993, 0.95371695074823, 0.92387953251129, 0.88701083317822,
    0.84339144581289, 0.79335334029124, 0.73727733681012, 0.67559020761566, 0.60876142900872, 0.53729960834682,
    0.46174861323503, 0.38268343236509, 0.30070579950427, 0.21643961393810, 0.13052619222005, 0.04361938736534,
]);
#[rustfmt::skip]
static START: [i32; 36] = window([
    0.08723877473068, 0.26105238444010, 0.43287922787620, 0.60141159900854, 0.76536686473018, 0.92349722647006,
    0.53729960834682, 0.60876142900872, 0.67559020761566, -0.73727733681012, -0.79335334029124, 0.84339144581289,
    0.88701083317822, 0.92387953251129, -0.95371695074823, -0.97629600711993, -0.99144486137381, -0.99904822158186,
    0.99999990000000, 0.99999990000000, 0.99999990000000, 0.99999990000000, 0.99999990000000, 0.99999990000000,
    0.99144486137381, 0.92387953251129, 0.79335334029124, 0.60876142900872, 0.38268343236509, 0.13052619222005,
    0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
]);
#[rustfmt::skip]
static STOP: [i32; 36] = window([
    0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
    0.13052619222005, 0.38268343236509, 0.60876142900872, -0.79335334029124, -0.92387953251129, 0.99144486137381,
    0.99999990000000, 0.99999990000000, -0.99999990000000, -0.99999990000000, -0.99999990000000, -0.99999990000000,
    0.99904822158186, 0.99144486137381, 0.97629600711993, 0.95371695074823, 0.92387953251129, 0.88701083317822,
    0.84339144581289, 0.79335334029124, 0.73727733681012, 0.67559020761566, 0.60876142900872, 0.53729960834682,
    0.46174861323503, 0.38268343236509, 0.30070579950427, 0.21643961393810, 0.13052619222005, 0.04361938736534,
]);
/// The first half; the second one mirrors it.
const SHORT: [i32; 6] = [
    fix(0.13052619222005, 31),
    fix(0.38268343236509, 31),
    fix(0.60876142900872, 31),
    fix(0.79335334029124, 31),
    fix(0.92387953251129, 31),
    fix(0.99144486137381, 31),
];

/// All subbands of a channel's granule, in place. The first `long` ones have long blocks whatever `block` is. `used` counts the subbands
/// that may be other than 0.
pub fn subbands(lines: &mut [Q; LINES], overlap: &mut [Q; LINES], block: u32, long: usize, used: usize) {
    let bands = lines
        .as_chunks_mut::<18>()
        .0
        .iter_mut()
        .zip(overlap.as_chunks_mut::<18>().0);
    for (band, (lines, history)) in bands.enumerate() {
        if band >= used + 2 {
            *lines = *history;
            *history = [ZERO; 18];
        } else {
            match if band < long { 0 } else { block } {
                0 => self::long(lines, history, &NORMAL),
                1 => self::long(lines, history, &START),
                2 => short(lines, history),
                _ => self::long(lines, history, &STOP),
            }
        }
        // The polyphase filter turns the odd subbands round
        if band & 1 != 0 {
            for v in lines.iter_mut().skip(1).step_by(2) {
                *v = -*v;
            }
        }
    }
}

const COS_SPLIT: [i32; 9] = [
    fix(0.50190991877167, 28),
    fix(0.51763809020504, 28),
    fix(0.55168895948125, 28),
    fix(0.61038729438073, 28),
    fix(0.70710678118655, 28),
    fix(0.87172339781055, 28),
    fix(1.18310079157625, 28),
    fix(1.93185165257814, 28),
    fix(5.73685662283493, 28),
];
/// For the lines from the first on, 31 bits after the point, and from the last on, 27 bits
const COS_FIRST: [i32; 9] = [
    fix(0.50047634258166, 31),
    fix(0.50431448029008, 31),
    fix(0.51213975715725, 31),
    fix(0.52426456257041, 31),
    fix(0.54119610014620, 31),
    fix(0.56369097343317, 31),
    fix(0.59284452371708, 31),
    fix(0.63023620700513, 31),
    fix(0.67817085245463, 31),
];
const COS_LAST: [i32; 9] = [
    fix(11.46279281302667, 27),
    fix(3.83064878777019, 27),
    fix(2.31011315767265, 27),
    fix(1.66275476171152, 27),
    fix(1.30656296487638, 27),
    fix(1.08284028510010, 27),
    fix(0.93057949835179, 27),
    fix(0.82133981585229, 27),
    fix(0.74009361646113, 27),
];

/// An MDCT of 18 lines to 36 samples: a DCT of 18 lines, by two of 9
#[inline(never)]
fn long(v: &mut [Q; 18], history: &mut [Q; 18], w: &[i32; 36]) {
    for i in 0..9 {
        let a = mul31(v[i], COS_FIRST[i]);
        let b = mul27(v[17 - i], COS_LAST[i]);
        v[i] = a + b;
        v[17 - i] = mul28(a - b, COS_SPLIT[i]);
    }
    let (even, odd) = v.split_at_mut(9);
    let (Some(even), Some(odd)) = (even.first_chunk_mut(), odd.first_chunk_mut()) else {
        return;
    };
    dct_9(even);
    dct_9(odd);

    let (t3, t4, t, t2) = (v[16], v[14], v[12], v[10]);
    v[16] = v[8];
    v[14] = v[7];
    v[12] = v[6];
    v[10] = v[5];
    v[8] = v[4];
    v[6] = v[3];
    v[4] = v[2];
    v[2] = v[1];
    v[1] = v[9] - t2;
    v[3] = v[11] - t2;
    v[5] = v[11] - t;
    v[7] = v[13] - t;
    v[9] = v[13] - t4;
    v[11] = v[15] - t4;
    v[13] = v[15] - t3;
    v[15] = v[17] - t3;

    let h = history;
    let (mut t2, mut t3) = (v[0], v[9]);
    for i in 0..6 {
        let next = v[i + 10];
        v[i + 10] = t3 + next;
        let t1 = v[i + 1];
        v[i] = h[i] + mul32(v[i + 10], w[i]);
        t3 = next;
        h[i] = -(t2 + t1);
        t2 = t1;
    }
    let last = v[16];
    v[16] = t3 + last;
    let t1 = v[7];
    v[6] = h[6] + mul31(v[16], w[6]);
    let h7 = h[7];
    h[6] = -(t2 + t1);
    h[7] = -(t1 + v[8]);
    let h8 = h[8];
    let last = v[17] + last;
    v[7] = h7 + mul31(last, w[7]);
    h[8] = -(v[8] + v[9]);
    v[8] = h8 + mul31(v[17], w[8]);
    v[9] = h[9] + mul31(v[17], w[9]);
    v[17] = h[17] + mul31(v[10], w[17]);
    v[10] = -v[16];
    v[16] = h[16] + mul31(v[11], w[16]);
    v[11] = -v[15];
    v[15] = h[15] + mul31(v[12], w[15]);
    v[12] = -v[14];
    v[14] = h[14] + mul31(v[13], w[14]);
    v[13] = h[13] + mul31(v[12], w[13]);
    v[12] = h[12] + mul31(v[11], w[12]);
    v[11] = h[11] + mul31(v[10], w[11]);
    v[10] = h[10] + mul31(last, w[10]);

    // The second half is symmetrical: each value serves twice
    let half = [h[8], h[7], h[6], h[5], h[4], h[3], h[2], h[1], h[0]];
    for (i, v) in half.into_iter().enumerate() {
        h[i] = mul31(v, w[18 + i]);
        h[17 - i] = mul31(v, w[35 - i]);
    }
}

fn dct_9(v: &mut [Q; 9]) {
    const fn c(v: f32) -> i32 {
        fix(v, 31)
    }
    const PI_9: i32 = c(0.93969262078591);
    const PI_2_9: i32 = c(0.76604444311898);
    const PI_4_9: i32 = c(0.17364817766693);
    const PI_5_9: i32 = c(-0.17364817766693);
    const PI_7_9: i32 = c(-0.76604444311898);
    const PI_8_9: i32 = c(-0.93969262078591);
    const PI_6: i32 = c(0.86602540378444);
    const PI_5_6: i32 = c(-0.86602540378444);
    const PI_5_18: i32 = c(0.64278760968654);
    const PI_7_18: i32 = c(0.34202014332567);
    const PI_11_18: i32 = c(-0.34202014332567);
    const PI_13_18: i32 = c(-0.64278760968654);
    const PI_17_18: i32 = c(-0.98480775301221);
    let (s0, s1, s2, s3) = (v[8] + v[0], v[7] + v[1], v[6] + v[2], v[5] + v[3]);
    let (d0, d1, d2, d3) = (
        (v[8] - v[0]) << 1,
        (v[7] - v[1]) << 1,
        (v[6] - v[2]) << 1,
        (v[5] - v[3]) << 1,
    );
    let (sum, middle) = (s0 + s2 + s3, s1 + v[4]);
    let rest = (s1 >> 1) - v[4];
    let (s0, s2, s3) = (s0 << 1, s2 << 1, s3 << 1);
    v[0] = sum + middle;
    v[6] = (sum >> 1) - middle;
    v[2] = rest + mul32(s0, PI_9) + mul32(s2, PI_5_9) + mul32(s3, PI_7_9);
    v[4] = -rest + mul32(s0, PI_2_9) + mul32(s2, PI_8_9) + mul32(s3, PI_4_9);
    v[8] = -rest + mul32(s0, PI_4_9) + mul32(s2, PI_2_9) + mul32(s3, PI_8_9);
    v[1] = mul32(d3, PI_11_18) + mul32(d2, PI_13_18) + mul32(d1, PI_5_6) + mul32(d0, PI_17_18);
    v[3] = mul32(d3 + d2 - d0, PI_6);
    v[5] = mul32(d3, PI_17_18) + mul32(d2, PI_7_18) + mul32(d1, PI_6) + mul32(d0, PI_13_18);
    v[7] = mul32(d3, PI_5_18) + mul32(d2, PI_17_18) + mul32(d1, PI_6) + mul32(d0, PI_11_18);
}

/// Three MDCTs of 6 lines to 12 samples each, one after the other in time
#[inline(never)]
fn short(v: &mut [Q; 18], history: &mut [Q; 18]) {
    let [(a0, a1), (b0, b1), (c0, c1)] = [0, 1, 2].map(|w| mdct_6(core::array::from_fn(|i| v[i * 3 + w])));
    let rise = |v: &[Q; 6], i: usize| mul31(v[i], SHORT[i]);
    let fall = |v: &[Q; 6], i: usize| mul31(v[i], SHORT[5 - i]);
    for i in 0..6 {
        v[i] = history[i];
        v[i + 6] = rise(&a0, i) + history[i + 6];
        v[i + 12] = fall(&a1, i) + rise(&b0, i) + history[i + 12];
        history[i] = fall(&b1, i) + rise(&c0, i);
        history[i + 6] = fall(&c1, i);
        history[i + 12] = ZERO;
    }
}

/// The two halves
fn mdct_6(mut v: [Q; 6]) -> ([Q; 6], [Q; 6]) {
    const COS: [i32; 6] = [
        round(0.50431448029008, 29),
        round(0.54119610014620, 29),
        round(0.63023620700513, 29),
        round(0.82133981585229, 29),
        round(1.30656296487638, 29),
        round(3.83064878777019, 29),
    ];
    for (v, cos) in v.iter_mut().zip(COS) {
        *v = mul29(*v, cos);
    }
    let v = dct_6(v);
    let [a, b, c] = [-(v[0] + v[1]), -(v[1] + v[2]), -(v[2] + v[3])];
    let (d, e) = (v[3] + v[4], v[4] + v[5]);
    ([d, e, v[5], -v[5], -e, -d], [c, b, a, a, b, c])
}

fn dct_6(v: [Q; 6]) -> [Q; 6] {
    const PI_6: i32 = round(0.86602540378444, 30);
    const PI_7_12: i32 = round(-0.25881904510252, 30);
    const PI_3_12: i32 = round(0.70710678118655, 30);
    const PI_11_12: i32 = round(-0.96592582628907, 30);
    let (s0, s1, s2) = (v[5] + v[0], v[4] + v[1], v[3] + v[2]);
    let (d0, d1, d2) = (v[5] - v[0], v[4] - v[1], v[3] - v[2]);
    let sum = s0 + s2;
    [
        sum + s1,
        mul30(d2, PI_7_12) + mul30(d1, -PI_3_12) + mul30(d0, PI_11_12),
        mul30(s0 - s2, PI_6),
        mul30(d2 + d1 - d0, PI_3_12),
        (sum >> 1) - s1,
        mul30(d2, PI_11_12) + mul30(d1, PI_3_12) + mul30(d0, PI_7_12),
    ]
}
