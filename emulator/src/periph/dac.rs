//! Sound output, 0xC00E0000, as far as the DMA goes. The stock firmware sends 16-bit samples to +4 by DMA, request 0x0A
//! (read in a run: channel 0, 0x800 halfwords). It sets timer 4 to twice the sample rate (read, 0x19774; the maker's
//! driver for related chips does the same), so one sample is taken every second time that timer 4 overflows
//! (inferred). Of the registers only the volume is modelled.
use std::collections::VecDeque;

pub const REQUEST: u32 = 0x0a;
/// The timer that sets the pace
pub const TIMER: usize = 4;
/// Overflows of the timer for one sample
pub const OVERFLOWS: u64 = 2;
/// R_DAC_PGA, bits 5-0 the volume. The stock firmware gives it 6 to 63 for the ten steps of its Setting menu (run)
pub const VOLUME: u32 = 0xc00e_002c;
/// Samples kept for whoever listens, unless told otherwise; older ones are dropped
const KEPT: usize = 0x8000;

pub struct Dac {
    /// The DMA channel being played and the samples it has left
    playing: Option<(usize, usize)>,
    /// Overflows since the last sample
    overflows: u64,
    pub samples: VecDeque<i16>,
    /// How many of them to keep
    pub kept: usize,
}

impl Default for Dac {
    fn default() -> Self {
        Dac {
            playing: None,
            overflows: 0,
            samples: VecDeque::new(),
            kept: KEPT,
        }
    }
}

impl Dac {
    /// The DMA channel `ch` begins to send `data`.
    pub fn play(&mut self, ch: usize, data: &[u8]) {
        self.playing = Some((ch, data.len() / 2));
        let new = data.as_chunks().0.iter().map(|b| i16::from_le_bytes(*b));
        self.samples.extend(new);
        let extra = self.samples.len().saturating_sub(self.kept);
        self.samples.drain(..extra);
    }
    /// Timer 4 has overflowed `n` times. Gives the DMA channel, if its transfer is now over.
    pub fn advance(&mut self, n: u64) -> Option<usize> {
        let n = self.overflows + n;
        self.overflows = n % OVERFLOWS;
        let n = n / OVERFLOWS;
        let (ch, left) = self.playing?;
        if n < left as u64 {
            self.playing = Some((ch, left - n as usize));
            return None;
        }
        self.playing = None;
        Some(ch)
    }
    /// The channel was stopped by the stock firmware.
    pub fn stop(&mut self, ch: usize) {
        if self.playing.is_some_and(|(c, _)| c == ch) {
            self.playing = None;
        }
    }
}
