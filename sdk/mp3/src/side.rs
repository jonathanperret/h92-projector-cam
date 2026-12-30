//! A frame's side information and a granule's scale factors (pvmp3_get_side_info.cpp, pvmp3_get_scale_factors.cpp,
//! pvmp3_mpeg2_get_scale_factors.cpp, pvmp3_mpeg2_get_scale_data.cpp).

use crate::Header;
use crate::bits::{Reservoir, Side};
use crate::tables::{SCALE_BITS, SCALE_COUNTS};

/// A channel's part of a granule, the unit of 576 samples
#[derive(Clone, Copy, Default)]
pub struct Granule {
    pub bits: u32,
    pub big_values: u32,
    pub gain: i32,
    pub scale_sizes: u32,
    /// 0: long blocks, 1: start, 2: short, 3: stop
    pub block: u32,
    pub mixed: bool,
    pub tables: [u8; 3],
    pub short_gains: [u8; 3],
    pub regions: [u8; 2],
    pub preflag: bool,
    /// The scale factors count twice
    pub coarse: bool,
    pub second_four: bool,
}

impl Granule {
    pub fn short(&self) -> bool {
        self.block == 2
    }
    /// `None`: not allowed
    fn read(bits: &mut Side, mpeg1: bool) -> Option<Granule> {
        let mut g = Granule {
            bits: bits.take(12),
            big_values: bits.take(9),
            gain: bits.take(8) as i32 - 210,
            scale_sizes: bits.take(if mpeg1 { 4 } else { 9 }),
            ..Granule::default()
        };
        if bits.flag() {
            g.block = bits.take(2);
            g.mixed = bits.flag();
            g.tables = [bits.take(5) as u8, bits.take(5) as u8, 0];
            g.short_gains = core::array::from_fn(|_| bits.take(3) as u8);
            g.regions = if g.short() && !g.mixed { [8, 12] } else { [7, 13] };
            if g.block == 0 {
                return None;
            }
        } else {
            g.tables = core::array::from_fn(|_| bits.take(5) as u8);
            g.regions = [bits.take(4) as u8, bits.take(3) as u8];
        }
        g.preflag = mpeg1 && bits.flag();
        g.coarse = bits.flag();
        g.second_four = bits.flag();
        Some(g)
    }
}

#[derive(Clone, Copy)]
pub struct Info {
    /// Where the main data begins, in bytes before this frame's
    pub back: u32,
    /// By granule, then channel
    pub granules: [[Granule; 2]; 2],
    /// By channel: groups of the first granule's scale factors that the second one takes over
    pub shared: [u32; 2],
}

impl Info {
    pub fn read(bits: &mut Side, header: &Header) -> Option<Info> {
        let (mpeg1, channels) = (header.version == 0, header.channels as usize);
        let mut info = Info {
            back: bits.take(if mpeg1 { 9 } else { 8 }),
            granules: Default::default(),
            shared: [0; 2],
        };
        // Private bits
        bits.take(match (mpeg1, channels) {
            (true, 1) => 5,
            (true, _) => 3,
            (false, n) => n as u32,
        });
        if mpeg1 {
            for shared in &mut info.shared[..channels] {
                *shared = bits.take(4);
            }
        }
        for granule in &mut info.granules[..if mpeg1 { 2 } else { 1 }] {
            for g in &mut granule[..channels] {
                *g = Granule::read(bits, mpeg1)?;
            }
        }
        Some(info)
    }
}

/// A channel's scale factors, by band; the short blocks' by window and band. The last ones are always 0, but for intensity stereo.
#[derive(Clone, Copy)]
pub struct Scales {
    pub long: [u8; 23],
    pub short: [[u8; 13]; 3],
}

impl Scales {
    pub const fn new() -> Self {
        Scales {
            long: [0; 23],
            short: [[0; 13]; 3],
        }
    }
    pub fn read_mpeg1(&mut self, g: &Granule, shared: u32, bits: &mut Reservoir) {
        let [low, high] = [0, 1].map(|i| SCALE_BITS[i][g.scale_sizes as usize & 15] as u32);
        if g.short() {
            if g.mixed {
                for v in &mut self.long[..8] {
                    *v = bits.take(low) as u8;
                }
            }
            for band in if g.mixed { 3 } else { 0 }..12 {
                for window in &mut self.short {
                    window[band] = bits.take(if band < 6 { low } else { high }) as u8;
                }
            }
            self.end_short();
        } else {
            for (i, group) in [0..6, 6..11, 11..16, 16..21].into_iter().enumerate() {
                if shared >> (3 - i) & 1 == 0 {
                    for v in &mut self.long[group] {
                        *v = bits.take(if i < 2 { low } else { high }) as u8;
                    }
                }
            }
            self.end_long();
        }
    }
    /// For the right channel with intensity stereo, `illegal` gets the values that mean "not for this band", in the bands' order.
    pub fn read_mpeg2(&mut self, g: &mut Granule, intensity_right: bool, bits: &mut Reservoir, illegal: &mut [u8; 40]) {
        let sizes = g.scale_sizes;
        g.preflag = false;
        let (sizes, counts) = if intensity_right {
            match sizes >> 1 {
                v @ 0..180 => ([v / 36, v % 36 / 6, v % 6, 0], 3),
                v @ 180..244 => ([(v - 180) >> 4, (v - 180) >> 2 & 3, (v - 180) & 3, 0], 4),
                v => ([(v - 244) / 3, (v - 244) % 3, 0, 0], 5),
            }
        } else {
            match sizes {
                v @ 0..400 => ([(v >> 4) / 5, (v >> 4) % 5, v >> 2 & 3, v & 3], 0),
                v @ 400..500 => ([((v - 400) >> 2) / 5, ((v - 400) >> 2) % 5, v & 3, 0], 1),
                v => {
                    g.preflag = true;
                    ([(v - 500) / 3, (v - 500) % 3, 0, 0], 2)
                }
            }
        };
        let kind = if !g.short() { 0 } else { 1 + g.mixed as usize };
        let mut read = [0; 40];
        *illegal = [0; 40];
        let mut places = read.iter_mut().zip(illegal.iter_mut());
        for (size, count) in sizes.into_iter().zip(SCALE_COUNTS[counts][kind]) {
            for (v, illegal) in places.by_ref().take(count as usize) {
                *v = bits.take(size) as u8;
                *illegal = ((1 << size) - 1) as u8;
            }
        }
        if g.short() {
            let mut next = 0;
            if g.mixed {
                self.long[..6].copy_from_slice(&read[..6]);
                next = 6;
                // To their places: three for each band, from band 3 on
                illegal.copy_within(6..33, 9);
            }
            for band in if g.mixed { 3 } else { 0 }..12 {
                for window in &mut self.short {
                    window[band] = read[next];
                    next += 1;
                }
            }
            self.end_short();
        } else {
            self.long[..21].copy_from_slice(&read[..21]);
            self.end_long();
        }
    }
    fn end_short(&mut self) {
        for window in &mut self.short {
            window[12] = 0;
        }
    }
    fn end_long(&mut self) {
        self.long[21..].fill(0);
    }
}
