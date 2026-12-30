//! Bits, the first ones highest (pvmp3_getbits.cpp).

const WORDS: usize = 2048;

/// The main data of the last frames, 8 KiB, in a ring. Unlike the original's, in words, so that 32 bits come with two loads.
pub struct Reservoir {
    words: [u32; WORDS],
    /// Next byte to fill
    filled: u32,
    /// Next bit to read. Both only grow, and wrap around
    pub at: u32,
}

impl Reservoir {
    pub const fn new() -> Self {
        Reservoir {
            words: [0; WORDS],
            filled: 0,
            at: 0,
        }
    }
    pub fn clear(&mut self) {
        (self.filled, self.at) = (0, 0);
    }
    pub fn fill(&mut self, data: &[u8]) {
        for b in data {
            let shift = 24 - (self.filled & 3) * 8;
            let word = &mut self.words[(self.filled >> 2) as usize % WORDS];
            *word = *word & !(0xFF << shift) | (*b as u32) << shift;
            self.filled = self.filled.wrapping_add(1);
        }
    }
    /// The next 32 bits, which are not taken yet
    #[inline(always)]
    pub fn window(&self) -> u32 {
        let (word, shift) = ((self.at >> 5) as usize, self.at & 31);
        self.words[word % WORDS] << shift | self.words[(word + 1) % WORDS] >> 1 >> (31 - shift)
    }
    #[inline(always)]
    pub fn skip(&mut self, n: u32) {
        self.at = self.at.wrapping_add(n);
    }
    /// At most 31 bits
    #[inline(always)]
    pub fn take(&mut self, n: u32) -> u32 {
        let v = self.window() >> 1 >> (31 - n);
        self.skip(n);
        v
    }
}

/// The side information. Zeros follow its end
pub struct Side<'a> {
    pub data: &'a [u8],
    pub at: usize,
}

impl Side<'_> {
    pub fn take(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |v, _| {
            let byte = self.data.get(self.at / 8).copied().unwrap_or(0) as u32;
            let bit = byte >> (7 - self.at % 8) & 1;
            self.at += 1;
            v << 1 | bit
        })
    }
    pub fn flag(&mut self) -> bool {
        self.take(1) != 0
    }
}
