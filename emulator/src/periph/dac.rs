//! Sound output, 0xC00E0000, as far as the DMA goes. The firmware sends 16-bit samples to +4 by DMA, request 0x0A
//! (read in a run: channel 0, 0x800 halfwords), and sets timer 4 to the sample rate (0x1979C): one sample is taken
//! each time timer 4 overflows (inferred). The registers themselves are not modelled.
use std::collections::VecDeque;

pub const REQUEST: u32 = 0x0a;
/// The timer that sets the pace
pub const TIMER: usize = 4;
/// Samples kept for whoever listens; older ones are dropped
const KEPT: usize = 0x8000;

#[derive(Default)]
pub struct Dac {
    /// The DMA channel being played and the samples it has left
    playing: Option<(usize, usize)>,
    pub samples: VecDeque<i16>,
}

impl Dac {
    /// The DMA channel `ch` begins to send `data`.
    pub fn play(&mut self, ch: usize, data: &[u8]) {
        self.playing = Some((ch, data.len() / 2));
        let new = data.as_chunks().0.iter().map(|b| i16::from_le_bytes(*b));
        self.samples.extend(new);
        let extra = self.samples.len().saturating_sub(KEPT);
        self.samples.drain(..extra);
    }
    /// `n` sample periods have passed. Gives the DMA channel, if its transfer is now over.
    pub fn advance(&mut self, n: u64) -> Option<usize> {
        let (ch, left) = self.playing?;
        if n < left as u64 {
            self.playing = Some((ch, left - n as usize));
            return None;
        }
        self.playing = None;
        Some(ch)
    }
    /// The channel was stopped by the firmware.
    pub fn stop(&mut self, ch: usize) {
        if self.playing.is_some_and(|(c, _)| c == ch) {
            self.playing = None;
        }
    }
}
