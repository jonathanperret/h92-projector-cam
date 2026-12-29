//! MIC, 0xC0200000, the microphone's converter, as far as the DMA goes. Read in the firmware's driver,
//! 0x135B0 to 0x13780, and in the sound recorder, 0x6380.
//!
//! +0x10 bit 0 on; +0x14 the samples, 16 bits, taken by DMA in words of two. The register 0xD0000070 of the
//! system controller sets the pace: bit 10 on, bits 9-0 samples each (value + 1) x 64 clock cycles (0x13638).
//!
//! The same facts are in docs/hardware/soc/audio.md.
//!
//! GUESS: the room is silent. A recorder that gets no samples keeps a video from ending (*run*).
use std::collections::VecDeque;

pub const DATA: u32 = 0xc020_0014;
/// The register that sets the pace
pub const PACE: u32 = 0xd000_0070;
const PACE_ON: u32 = 1 << 10;

#[derive(Default)]
pub struct Mic {
    /// The DMA channel that takes the samples, and how many are left in each buffer: the recorder gives the second
    /// while the first is being filled (*run*)
    buffers: VecDeque<(usize, u64)>,
    /// Clock cycles since the last sample
    elapsed: u64,
}

impl Mic {
    /// The DMA channel `ch` begins to take `samples`.
    pub fn take(&mut self, ch: usize, samples: usize) {
        self.buffers.push_back((ch, samples as u64));
    }
    /// Gives the DMA channel, if a buffer is now full. `pace`: the register at `PACE`.
    pub fn advance(&mut self, cycles: u64, pace: u32) -> Option<usize> {
        let (ch, left) = self.buffers.front_mut()?;
        if pace & PACE_ON == 0 {
            return None;
        }
        let each = 64 * ((pace & 0x3ff) as u64 + 1);
        self.elapsed += cycles;
        *left = left.saturating_sub(self.elapsed / each);
        self.elapsed %= each;
        let full = (*left == 0).then_some(*ch);
        if full.is_some() {
            self.buffers.pop_front();
        }
        full
    }
    /// The channel was stopped by the firmware.
    pub fn stop(&mut self, ch: usize) {
        self.buffers.retain(|(c, _)| *c != ch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_buffers_fill_one_after_the_other() {
        let mut m = Mic::default();
        m.take(0, 10);
        m.take(0, 10);
        let pace = PACE_ON | 1; // 128 cycles for each sample
        assert_eq!(m.advance(1_000_000, 0), None);
        assert_eq!(m.advance(1279, pace), None);
        assert_eq!(m.advance(1, pace), Some(0));
        assert_eq!(m.advance(1279, pace), None);
        assert_eq!(m.advance(1, pace), Some(0));
        assert_eq!(m.advance(1280, pace), None);
    }
}
