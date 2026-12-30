//! From the subbands to the sound: the polyphase filter (pvmp3_poly_phase_synthesis.cpp, pvmp3_dct_16.cpp,
//! pvmp3_polyphase_filter_window.cpp; of pvmp3_equalizer.cpp, the flat one).

use crate::LINES;
use crate::fixed::{Q, fix, mul27, mul31, mul32};
use crate::tables::WINDOW;

/// What the filter keeps from one granule to the next: the transforms of the last 15 steps, behind those of a granule
pub const MEMORY: usize = 480 + LINES;

const fn c(v: f32) -> i32 {
    fix(v, 31)
}
const COS_2_16: i32 = c(0.54119610014620);
const COS_6_16: i32 = c(0.65328148243819);
const COS_4_16: i32 = c(0.70710678118655);

/// A granule: 18 steps of 32 samples, to every `step`th place of `out`
pub fn polyphase(lines: &[Q; LINES], memory: &mut [Q; MEMORY], out: &mut [i16], step: usize) {
    for (slot, out) in out.chunks_mut(32 * step).enumerate().take(18) {
        let Some(memory) = memory[LINES - 32 - slot * 32..].first_chunk_mut::<512>() else {
            return;
        };
        let Some(new) = memory.first_chunk_mut::<32>() else {
            return;
        };
        for (to, band) in new.iter_mut().zip(lines.as_chunks::<18>().0) {
            *to = band[slot];
        }
        dct_32(new);
        filter(memory, out, step);
    }
    memory.copy_within(..480, LINES);
}

fn dct_32(v: &mut [Q; 32]) {
    // From the middle on, 27 bits after the point
    const COS_HIGH: [i32; 6] = [
        fix(10.19000812354803, 27),
        fix(3.40760841846872, 27),
        fix(2.05778100995341, 27),
        fix(1.48416461631417, 27),
        fix(1.16943993343288, 27),
        fix(0.97256823786196, 27),
    ];
    const COS_LOW: [i32; 10] = [
        c(0.83934964541553),
        c(0.74453627100230),
        c(0.67480834145501),
        c(0.62250412303566),
        c(0.58293496820613),
        c(0.55310389603444),
        c(0.53104259108978),
        c(0.51544730992262),
        c(0.50547095989754),
        c(0.50060299823520),
    ];
    let (low, high) = v.split_at_mut(16);
    let (Some(low), Some(high)) = (low.first_chunk_mut::<16>(), high.first_chunk_mut::<16>()) else {
        return;
    };
    for i in 0..16 {
        let (a, b) = (low[15 - i], high[i]);
        low[15 - i] = a + b;
        high[i] = if i < 6 {
            mul27(a - b, COS_HIGH[i])
        } else {
            mul31(a - b, COS_LOW[i - 6])
        };
    }
    dct_16(high, true);
    dct_16(low, false);
    merge(v);
}

/// `minus`: changes the sign of the odd results
#[inline(never)]
fn dct_16(v: &mut [Q; 16], minus: bool) {
    let mut o0 = mul32(v[0] - v[15], c(0.50241928618816));
    let mut o7 = mul32((v[7] - v[8]) << 3, c(0.63764357733614));
    let mut o1 = mul32(v[1] - v[14], c(0.52249861493969));
    let mut o6 = mul32((v[6] - v[9]) << 1, c(0.86122354911916));
    let mut o2 = mul32(v[2] - v[13], c(0.56694403481636));
    let mut o5 = mul32((v[5] - v[10]) << 1, c(0.53033884299517));
    let mut o3 = mul32(v[3] - v[12], c(0.64682178335999));
    let mut o4 = mul32(v[4] - v[11], c(0.78815462345125));
    let (s0, s1, s2, s3) = (v[0] + v[15], v[1] + v[14], v[2] + v[13], v[3] + v[12]);
    let (s4, s5, s6, s7) = (v[4] + v[11], v[5] + v[10], v[6] + v[9], v[7] + v[8]);

    let (e0, t7) = (mul32(s0 - s7, c(0.50979557910416)), s0 + s7);
    let (t6, e1) = (mul32(s1 - s6, c(0.60134488693505)), s1 + s6);
    let (t5, e2) = (mul32(s2 - s5, c(0.89997622313642)), s2 + s5);
    let (t4, t1) = (mul32((s3 - s4) << 2, c(0.64072886193538)), s3 + s4);
    let (t0, t1) = (t7 + t1, mul32(t7 - t1, COS_2_16));
    let (t3, t7) = (mul31(e1 - e2, COS_6_16), e1 + e2);
    v[0] = (t0 + t7) >> 1;
    v[8] = mul32(t0 - t7, COS_4_16);
    let t0 = mul31(t1 - t3, COS_4_16);
    v[4] = t1 + t3 + t0;
    v[12] = t0;

    let (t1, t7) = (mul31(e0 - t4, COS_2_16), e0 + t4);
    let (t3, t6) = (mul32((t6 - t5) << 2, COS_6_16), t6 + t5);
    let (t4, t6) = (mul31(t7 - t6, COS_4_16), t6 + t7);
    let t7 = mul31(t1 - t3, COS_4_16);
    let t1 = t1 + t3 + t7;
    v[2] = t1 + t6;
    v[6] = t1 + t4;
    v[10] = t7 + t4;
    v[14] = t7;

    (o0, o7) = (mul31(o0 - o7, c(0.50979557910416)), o0 + o7);
    (o1, o6) = (mul31(o1 - o6, c(0.60134488693505)), o1 + o6);
    (o5, o2) = (mul31(o2 - o5, c(0.89997622313642)), o2 + o5);
    (o3, o4) = (mul32((o3 - o4) << 3, c(0.6407288619354)), o3 + o4);
    if minus {
        (o0, o1, o2, o3) = (-o0, -o1, -o2, -o3);
        (o4, o5, o6, o7) = (-o4, -o5, -o6, -o7);
    }
    let (t2, t0) = (mul31(o0 - o3, COS_2_16), o3 + o0);
    let (t1, t7) = (mul31(o7 - o4, COS_2_16), o7 + o4);
    let (t4, t6) = (mul32((o6 - o2) << 2, COS_6_16), o6 + o2);
    let (t5, o1) = (mul32((o1 - o5) << 2, COS_6_16), o1 + o5);
    let v13 = mul31(t1 - t4, COS_4_16);
    let v5 = t1 + t4 + v13;
    let v9 = mul31(t7 - t6, COS_4_16);
    let v1 = t7 + t6;
    let (t4, t0) = (mul31(t0 - o1, COS_4_16), t0 + o1);
    let t6 = mul31(t2 - t5, COS_4_16);
    let t2 = t2 + t5 + t6;
    let t0 = t0 + t2;
    v[1] = v1 + t0;
    v[3] = t0 + v5;
    let t2 = t2 + t4;
    v[5] = t2 + v5;
    v[7] = t2 + v9;
    let t4 = t4 + t6;
    v[9] = t4 + v9;
    v[11] = t4 + v13;
    v[13] = t6 + v13;
    v[15] = t6;
}

/// Both halves' results to their places
fn merge(v: &mut [Q; 32]) {
    let (t0, t1, t2, t3) = (v[14], v[12], v[10], v[8]);
    v[14] = v[7];
    v[12] = v[6];
    v[10] = v[5];
    v[8] = v[4];
    v[6] = v[3];
    v[4] = v[2];
    v[2] = v[1];
    v[1] = v[16] + v[17];
    v[16] = t3;
    v[3] = v[18] + v[17];
    v[5] = v[19] + v[18];
    v[18] = v[9];
    v[7] = v[20] + v[19];
    v[9] = v[21] + v[20];
    v[20] = t2;
    let (t2, t3) = (v[13], v[11]);
    v[11] = v[22] + v[21];
    v[13] = v[23] + v[22];
    v[22] = t3;
    let t3 = v[15];
    v[15] = v[24] + v[23];
    v[17] = v[25] + v[24];
    v[19] = v[26] + v[25];
    v[21] = v[27] + v[26];
    v[23] = v[28] + v[27];
    v[24] = t1;
    v[25] = v[29] + v[28];
    v[26] = t2;
    v[27] = v[30] + v[29];
    v[28] = t0;
    v[29] = v[30] + v[31];
    v[30] = t3;
}

/// Half a step of a sample, 6 bits after the point
const HALF: Q = core::num::Wrapping(0x20);

fn sample(sum: Q) -> i16 {
    (sum.0 >> 6).clamp(i16::MIN as i32, i16::MAX as i32) as i16
}

/// 32 samples from the last 16 transforms. This takes about 40 % of the decoder's time.
#[inline(never)]
// Not on the computer, whose stable compiler does not know it yet
#[cfg_attr(target_os = "none", optimize(size))]
fn filter(memory: &[Q; 512], out: &mut [i16], step: usize) {
    let mut put = |at: usize, sum: Q| {
        if let Some(out) = out.get_mut(at * step) {
            *out = sample(sum);
        }
    };
    let (windows, last) = WINDOW.split_at(240);
    for (j, w) in (1..16).zip(windows.as_chunks::<16>().0) {
        // Two samples, that lie at the same distance of the middle one
        let (Some(up), Some(down)) = (
            memory[16 + j..].first_chunk::<449>(),
            memory[16 - j..].first_chunk::<481>(),
        ) else {
            return;
        };
        let (mut one, mut two) = (HALF, HALF);
        for (i, w) in w.as_chunks::<4>().0.iter().enumerate() {
            let (a, b) = (up[64 * i], down[480 - 64 * i]);
            one += mul32(a, w[0]);
            two += mul32(b, w[0]);
            two += mul32(a, w[1]);
            one -= mul32(b, w[1]);
            let (a, b) = (down[32 + 64 * i], up[448 - 64 * i]);
            one += mul32(a, w[2]);
            two -= mul32(b, w[2]);
            two += mul32(a, w[3]);
            one += mul32(b, w[3]);
        }
        put(j, one);
        put(32 - j, two);
    }
    // The first sample and the middle one
    let (mut one, mut two) = (HALF, HALF);
    for (part, w) in memory.as_chunks::<64>().0.iter().zip(last.as_chunks::<3>().0) {
        one += mul32(part[16], w[0]) + mul32(part[48], w[1]);
        two += mul32(part[32], w[2]);
    }
    put(0, one);
    put(16, two);
}
