//! The spectrum's Huffman codes (pvmp3_huffman_parsing.cpp, pvmp3_huffman_decoding.cpp, pvmp3_decode_huff_cw.cpp).

use crate::bits::Reservoir;
use crate::fixed::{Q, ZERO, q};
use crate::side::Granule;
use crate::tables::*;
use crate::{Header, LINES};

/// A code: its bits come first in `window`. Gives x and y, 4 bits each, then the code's length, 8 bits.
macro_rules! codes {
    ($($name:ident: $bits:literal bits of $table:ident, $([$shift:literal $least:literal $at:literal])* then $last:literal $rest:literal;)*) => {$(
        #[inline(always)]
        fn $name(window: u32) -> u32 {
            let code = window >> (32 - $bits);
            let at = $(if code >> $shift >= $least { (code >> $shift) - $least + $at } else)* { (code >> $last) + $rest };
            $table[at as usize] as u32
        }
    )*};
}
// The first bits tell how many bits are worth looking up: [how many are left out, from which value on, place in the table]
codes! {
    code_1: 3 bits of HUFF_1, then 0 0;
    code_2: 6 bits of HUFF_2, [3 1 0] then 0 7;
    code_3: 6 bits of HUFF_3, [3 1 0] then 0 7;
    code_5: 8 bits of HUFF_5, [5 1 0] [1 2 7] then 0 21;
    code_6: 7 bits of HUFF_6, [3 3 0] [1 1 13] then 0 24;
    code_7: 10 bits of HUFF_7, [7 2 0] [4 7 6] [1 2 15] then 0 69;
    code_8: 11 bits of HUFF_8, [7 2 0] [5 5 14] [2 3 17] then 0 54;
    code_9: 9 bits of HUFF_9, [5 5 0] [3 6 11] [1 4 25] then 0 45;
    code_10: 11 bits of HUFF_10, [10 1 0] [7 3 1] [5 8 6] [3 18 10] [2 24 24] [1 12 36] then 0 72;
    code_11: 11 bits of HUFF_11, [8 3 0] [6 7 5] [3 32 10] [2 10 34] [1 8 88] then 0 100;
    code_12: 10 bits of HUFF_12, [7 5 0] [5 12 3] [4 17 11] [2 32 18] [1 16 54] then 0 102;
    code_13: 19 bits of HUFF_13, [18 1 0] [15 4 1] [11 32 5] [9 64 37] [8 64 101] [7 64 165] [6 32 229] [5 32 325] [4 32 357] [3 32 389]
        [2 2 421] then 0 483;
    code_15: 13 bits of HUFF_15, [9 10 0] [6 39 6] [4 62 47] [3 60 141] [2 64 205] [1 32 261] then 0 357;
    code_16: 17 bits of HUFF_16, [16 1 0] [13 4 1] [9 38 5] [7 94 31] [5 214 89] [4 384 315] [3 704 251] [8 14 359] [2 868 383]
        [0 3456 367] then 6 411;
    code_24: 12 bits of HUFF_24, [6 41 0] [3 218 23] [2 336 133] [1 520 233] [0 1024 385] [8 3 433] [1 352 401] then 4 434;
}

/// Fills `out` with pairs of one code. `LONG`: a value of 15 is followed by `more` bits to add.
#[inline(always)]
fn pairs<const LONG: bool>(code: impl Fn(u32) -> u32, more: u32, bits: &mut Reservoir, out: &mut [Q]) {
    for pair in out.as_chunks_mut::<2>().0 {
        let mut window = bits.window();
        let word = code(window);
        let mut taken = word & 0xFF;
        window <<= taken;
        let xy = [word >> 12, word >> 8 & 15];
        for (v, out) in xy.into_iter().zip(pair) {
            let mut v = v as i32;
            if LONG && v == 15 {
                bits.skip(taken);
                v += bits.take(more) as i32;
                (window, taken) = (bits.window(), 0);
            }
            if v != 0 {
                if window >> 31 != 0 {
                    v = -v;
                }
                window <<= 1;
                taken += 1;
            }
            *out = q(v);
        }
        bits.skip(taken);
    }
}

type Pairs = fn(u32, &mut Reservoir, &mut [Q]);
macro_rules! table {
    ($long:literal $code:ident) => {
        |more, bits, out| pairs::<$long>($code, more, bits, out)
    };
}
const NONE: Pairs = |_, _, out| out.fill(ZERO);
const LONG_16: Pairs = table!(true code_16);
const LONG_24: Pairs = table!(true code_24);

/// By `table_select`: the bits to add to a 15, and the codes
#[rustfmt::skip]
static TABLES: [(u8, Pairs); 32] = [
    (0, NONE), (0, table!(false code_1)), (0, table!(false code_2)), (0, table!(false code_3)),
    (0, NONE), (0, table!(false code_5)), (0, table!(false code_6)), (0, table!(false code_7)),
    (0, table!(false code_8)), (0, table!(false code_9)), (0, table!(false code_10)), (0, table!(false code_11)),
    (0, table!(false code_12)), (0, table!(false code_13)), (0, NONE), (0, table!(false code_15)),
    (1, LONG_16), (2, LONG_16), (3, LONG_16), (4, LONG_16), (6, LONG_16), (8, LONG_16), (10, LONG_16), (13, LONG_16),
    (4, LONG_24), (5, LONG_24), (6, LONG_24), (7, LONG_24), (8, LONG_24), (9, LONG_24), (11, LONG_24), (13, LONG_24),
];

/// Four values of -1, 0 or 1. The code's bits are v, w, x, y.
fn four(second: bool, bits: &mut Reservoir) -> [Q; 4] {
    let mut window = bits.window();
    let (vwxy, mut taken) = if second {
        (15 - (window >> 28), 4)
    } else if window >> 31 != 0 {
        (0, 1)
    } else {
        let word = HUFF_32[(window >> 26) as usize] as u32;
        (word >> 8, word & 0xFF)
    };
    window <<= taken;
    let four = core::array::from_fn(|i| {
        if vwxy >> (3 - i) & 1 == 0 {
            return ZERO;
        }
        let minus = window >> 31 != 0;
        window <<= 1;
        taken += 1;
        q(if minus { -1 } else { 1 })
    });
    bits.skip(taken);
    four
}

/// Reads a channel's values of a granule, whose bits began at `start`. Gives how many lines may be other than 0. The lines after them keep
/// what was there.
pub fn read(lines: &mut [Q; LINES], granule: &Granule, start: u32, header: &Header, bits: &mut Reservoir) -> usize {
    let bands = &BANDS[header.table()];
    let first = granule.regions[0] as usize + 1;
    let (one, two) = if granule.short() {
        let one = if header.version == 0 {
            12
        } else {
            bands.short[first / 3] as usize
        };
        (one * 3, LINES)
    } else {
        // Damaged files may have more bands than there are
        let second = first + granule.regions[1] as usize + 1;
        (bands.long[first] as usize, bands.long[second.min(22)] as usize)
    };
    let big = (granule.big_values as usize * 2).min(LINES);
    let (one, two) = (one.min(big), two.min(big));
    for (part, table) in [(0..one, 0), (one..two, 1), (two..big, 2)] {
        let (more, pairs) = TABLES[granule.tables[table] as usize % TABLES.len()];
        if let Some(lines) = lines.get_mut(part) {
            pairs(more as u32, bits, lines);
        }
    }
    let end = start.wrapping_add(granule.bits);
    let left = |bits: &Reservoir| end.wrapping_sub(bits.at) as i32;
    let mut at = big;
    while left(bits) > 0 && at < LINES {
        let four = four(granule.second_four, bits);
        for (to, v) in lines[at..].iter_mut().zip(four) {
            *to = v;
        }
        at += 4;
    }
    at = at.min(LINES);
    if left(bits) < 0 {
        // The last ones were no longer this granule's bits
        at = at.saturating_sub(4);
        for to in &mut lines[at..at + 4] {
            *to = ZERO;
        }
    }
    bits.at = end;
    at
}
