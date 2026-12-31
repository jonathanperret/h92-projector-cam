//! MIC, 0xC0200000, the microphone's converter, as far as the DMA goes. Read in the stock firmware's driver,
//! 0x135B0 to 0x13780, and in the sound recorder, 0x6380.
//!
//! +0x10 bit 0 on; +0x14 the samples, 16 bits, taken by DMA in words of two. The register 0xD0000070 of the
//! system controller sets the pace: bit 10 on, bits 9-0 samples each (value + 1) x 64 clock cycles (0x13638).
//!
//! The same facts are in docs/hardware/soc/audio.md.
//!
//! The room has a steady tone, so that a sound can be followed from here to the card and back to the loudspeaker.
//! A test can put other samples before it.
//! GUESS: how loud a sample is; signed samples, since the recorder stores them in its files as they are (*run*).
//! A recorder that gets no samples keeps a video from ending (*run*).
use std::collections::VecDeque;

pub const DATA: u32 = 0xc020_0014;
/// The register that sets the pace
pub const PACE: u32 = 0xd000_0070;
const PACE_ON: u32 = 1 << 10;

/// One period of the tone, a sine: 1000 Hz at the 16000 samples a second that the stock firmware sets
const TONE: [i16; 16] = [
    0, 3135, 5793, 7568, 8192, 7568, 5793, 3135, 0, -3135, -5793, -7568, -8192, -7568, -5793, -3135,
];

/// Memory that a DMA channel fills with samples
pub struct Buffer {
    pub ch: usize,
    pub to: u32,
    samples: usize,
}

#[derive(Default)]
pub struct Mic {
    /// The recorder gives the second buffer while the first is being filled (*run*)
    buffers: VecDeque<Buffer>,
    /// Samples taken for the first buffer
    taken: u64,
    /// Samples taken in all, for the tone
    count: usize,
    /// What the microphone hears before the tone goes on
    pub first: VecDeque<i16>,
    /// Clock cycles since the last sample
    elapsed: u64,
}

impl Mic {
    /// The DMA channel `ch` begins to take `samples`, for the memory at `to`.
    pub fn take(&mut self, ch: usize, to: u32, samples: usize) {
        self.buffers.push_back(Buffer { ch, to, samples });
    }
    /// True if a buffer is now full: `full` gives it. `pace`: the register at `PACE`.
    pub fn advance(&mut self, cycles: u64, pace: u32) -> bool {
        let Some(first) = self.buffers.front() else {
            return false;
        };
        if pace & PACE_ON == 0 {
            return false;
        }
        let each = 64 * ((pace & 0x3ff) as u64 + 1);
        self.elapsed += cycles;
        self.taken += self.elapsed / each;
        self.elapsed %= each;
        self.taken >= first.samples as u64
    }
    /// The first buffer, if it is full, and its samples as bytes
    pub fn full(&mut self) -> Option<(Buffer, Vec<u8>)> {
        let left = self
            .taken
            .checked_sub(self.buffers.front()?.samples as u64)?;
        let b = self.buffers.pop_front()?;
        self.taken = left;
        let samples = self.count..self.count + b.samples;
        self.count = samples.end;
        let data = samples
            .flat_map(|n| self.first.pop_front().unwrap_or(TONE[n % 16]).to_le_bytes())
            .collect();
        Some((b, data))
    }
    /// The channel was stopped by the stock firmware: what its buffers lack never comes.
    pub fn stop(&mut self, ch: usize) {
        self.buffers.retain(|b| b.ch != ch);
        if self.buffers.is_empty() {
            self.taken = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_buffers_fill_one_after_the_other() {
        let mut m = Mic::default();
        m.take(0, 0x1000, 10);
        m.take(0, 0x2000, 10);
        let pace = PACE_ON | 1; // 128 cycles for each sample
        assert!(!m.advance(1_000_000, 0));
        assert!(!m.advance(1279, pace));
        assert!(m.full().is_none());
        assert!(m.advance(1, pace));
        let (first, a) = m.full().unwrap();
        assert!(!m.advance(1279, pace));
        assert!(m.advance(1, pace));
        let (second, b) = m.full().unwrap();
        assert_eq!((first.to, second.to), (0x1000, 0x2000));
        // The tone goes on from one to the other
        let all = [a, b].concat();
        assert_eq!(all[4 * 2..][..2], 8192i16.to_le_bytes());
        assert_eq!(all[12 * 2..][..2], (-8192i16).to_le_bytes());
        assert!(!m.advance(1280, pace));
    }
}
