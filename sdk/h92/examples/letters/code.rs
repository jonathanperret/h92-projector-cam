//! Letters by sound of 18 to 21 kHz: what the app `letters` makes of the microphone's samples. Without the camera, so that the
//! test can run it on the computer. `tools/letters/letters.py` sends them, and holds the same code.
//!
//! - One tone at a time, in slots of 60 ms. There are 16 tones, in two sets of 8 that take turns, so that the echo of one slot
//!   is not taken for the tone of the next.
//! - A letter is a start mark of 6 tones, 5 tones for its 6 bits, and a slot of silence.
//! - The 5 tones are the values at five places of a line over the field of 8 elements: two letters have one tone in common at
//!   most. The letter is chosen by all five together. If a second one is nearly as good, it is damaged.
use alloc::vec::Vec;

/// In the order of their numbers
pub const LETTERS: &[u8; 64] = b" ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,:;!?'\"-+*/=()@#%&_<>$[]|\n";
const TONES: usize = 16;
/// Thousandths of a hertz
const LOWEST: u64 = 18_187_500;
const STEP: u64 = 187_500;
/// In blocks of 10 ms: a slot, and the part of it that counts
const SLOT: u64 = 6;
const WINDOW: usize = 5;
const MARK: [usize; 6] = [2, 5, 7, 0, 4, 3];
const PLACES: usize = 5;
/// The share that the mark's tones have of the energy of their sets, on average, at least
const MARK_SHARE: f32 = 0.39;
/// By how much the best letter must be ahead of the second best, in the sum of five such shares
const AHEAD: f32 = 0.8;
/// Blocks left out at the start, while the converter settles, and those that then give the first idea of the noise
const SETTLE: u64 = 50;
const FIRST: u64 = 100;
/// Blocks that are kept, more than a mark
const KEPT: usize = 40;

/// The product in the field of 8 elements, where x^3 = x + 1.
fn times(a: usize, b: usize) -> usize {
    let p = (a * (b & 1)) ^ ((a << 1) * (b >> 1 & 1)) ^ ((a << 2) * (b >> 2 & 1));
    let p = p ^ (0b10110 * (p >> 4 & 1));
    p ^ (0b1011 * (p >> 3 & 1))
}
/// The value, 0 to 7, of a letter at a place; turned from place to place, so that no letter stays on one tone.
fn value(letter: usize, place: usize) -> usize {
    (((letter >> 3) ^ times(letter & 7, place)) + 3 * place) % 8
}

/// The sine of a whole turn, with 14 bits of fraction.
fn sine() -> [i16; 1024] {
    core::array::from_fn(|i| {
        const ONE: i64 = 1 << 30;
        let x = ((i as u32) << 22) as i32 as i64;
        // In quarter turns, from -1 to 1
        let x = if x.abs() > ONE { x.signum() * 2 * ONE - x } else { x };
        let times = |a: i64, b: i64| (a * b) >> 30;
        let mut sum = -5_026_948;
        for term in [85_569_286, -693_598_668, 1_686_629_713] {
            sum = term + times(times(x, x), sum);
        }
        (times(x, sum) >> 16) as i16
    })
}

enum State {
    /// Looks for a mark. The best so far: how strong, and its last block
    Mark(Option<(f32, u64)>),
    /// The last block of the slot at this place, and the sums of the shares for each letter
    Letter(u64, usize, Vec<f32>),
}

pub struct Decoder {
    sine: [i16; 1024],
    millihertz: u64,
    /// The last four samples; those of the block under way, without what is low in them
    before: [i32; 4],
    block: Vec<i32>,
    blocks: u64,
    samples: u64,
    phases: [u32; TONES],
    steps: [u32; TONES],
    /// The last blocks: the amplitudes of the tones, and their energies in the window that ends there
    parts: [[(f32, f32); TONES]; WINDOW],
    energies: [[f32; TONES]; KEPT],
    noise: [f32; TONES],
    state: State,
    /// No mark ends before this block: one letter's tones are not taken for the next one's mark
    earliest: u64,
}

impl Decoder {
    /// For so many thousandths of samples a second.
    pub fn new(millihertz: u64) -> Decoder {
        let step = |i| (((LOWEST + STEP * i as u64) << 32) / millihertz) as u32;
        Decoder {
            sine: sine(),
            millihertz,
            before: [0; 4],
            block: Vec::with_capacity(512),
            blocks: 0,
            samples: 0,
            phases: [0; TONES],
            steps: core::array::from_fn(step),
            parts: [[(0.0, 0.0); TONES]; WINDOW],
            energies: [[0.0; TONES]; KEPT],
            noise: [0.0; TONES],
            state: State::Mark(None),
            earliest: 0,
        }
    }
    /// Takes the next samples. `tell` gets each letter, or `None` for one that is damaged.
    pub fn add(&mut self, samples: &[i16], mut tell: impl FnMut(Option<u8>)) {
        for s in samples {
            let x = *s as i32;
            let [a, b, c, d] = self.before;
            self.before = [x, a, b, c];
            // Four differences: 13 times as much at 19 kHz, and next to nothing of voices and hum
            self.block.push(x - 4 * a + 6 * b - 4 * c + d);
            self.samples += 1;
            if self.samples == (self.blocks + 1) * self.millihertz / 100_000 {
                if let Some(letter) = self.block_over() {
                    tell(letter)
                }
                self.blocks += 1;
                self.block.clear();
            }
        }
    }

    fn block_over(&mut self) -> Option<Option<u8>> {
        let now = self.blocks;
        for tone in 0..TONES {
            let (mut phase, step) = (self.phases[tone], self.steps[tone]);
            let (mut re, mut im) = (0i64, 0i64);
            for s in &self.block {
                let i = (phase >> 22) as usize;
                re += *s as i64 * self.sine[i & 1023] as i64;
                im += *s as i64 * self.sine[(i + 256) & 1023] as i64;
                phase = phase.wrapping_add(step);
            }
            self.phases[tone] = phase;
            self.parts[now as usize % WINDOW][tone] = ((re >> 14) as f32, (im >> 14) as f32);
        }
        let energies = core::array::from_fn(|tone| {
            let parts = self.parts.iter().map(|p| p[tone]);
            let (re, im) = parts.fold((0.0, 0.0), |(a, b), (re, im)| (a + re, b + im));
            re * re + im * im
        });
        self.energies[now as usize % KEPT] = energies;
        if now < SETTLE {
            return None;
        }
        if now < SETTLE + FIRST {
            for (noise, e) in self.noise.iter_mut().zip(energies) {
                // Never 0, for a microphone that gives nothing
                *noise += e / FIRST as f32 + 1.0;
            }
            return None;
        }
        for (noise, e) in self.noise.iter_mut().zip(energies) {
            // Follows the median, which tones that come and go hardly move: tenfold in 8 s
            *noise *= if e > *noise { 1.003 } else { 0.997 };
        }
        match &mut self.state {
            State::Mark(_) if now >= self.earliest => self.look_for_mark(now),
            State::Mark(_) => {}
            State::Letter(end, ..) if now < *end => {}
            State::Letter(end, place, sums) => {
                let (at, mut sums) = (*place, core::mem::take(sums));
                let next = *end + SLOT;
                let shares = self.shares(now, at % 2);
                for (letter, sum) in sums.iter_mut().enumerate() {
                    *sum += shares[value(letter, at)];
                }
                if at + 1 < PLACES {
                    self.state = State::Letter(next, at + 1, sums);
                    return None;
                }
                self.state = State::Mark(None);
                let best = (0..64).fold(0, |b, i| if sums[i] > sums[b] { i } else { b });
                let clear = (0..64).all(|i| i == best || sums[best] - sums[i] > AHEAD);
                if clear {
                    self.earliest = now + SLOT * MARK.len() as u64;
                }
                return Some(clear.then_some(LETTERS[best]));
            }
        }
        None
    }

    /// The share of each tone of a set in the energy of the set, in the window that ends with this block.
    fn shares(&self, block: u64, set: usize) -> [f32; 8] {
        let e = &self.energies[block as usize % KEPT];
        let of: [f32; 8] = core::array::from_fn(|i| e[2 * i + set] / self.noise[2 * i + set]);
        let sum = of.iter().sum::<f32>() + 1e-9;
        of.map(|e| e / sum)
    }
    fn look_for_mark(&mut self, now: u64) {
        let State::Mark(mut best) = self.state else { return };
        let (mut share, mut strength) = (0.0, 0.0);
        for (i, value) in MARK.iter().enumerate() {
            let block = now - SLOT * (MARK.len() - 1 - i) as u64;
            share += self.shares(block, i % 2)[*value];
            let tone = 2 * value + i % 2;
            strength += self.energies[block as usize % KEPT][tone] / self.noise[tone];
        }
        // The shares are alike for some blocks; the tones are strongest where the slots are met
        if share > MARK_SHARE * MARK.len() as f32 && best.is_none_or(|(s, _)| strength > s) {
            best = Some((strength, now));
        }
        self.state = match best {
            Some((_, end)) if now >= end + SLOT / 2 => State::Letter(end + SLOT, 0, alloc::vec![0.0; 64]),
            _ => State::Mark(best),
        };
    }
}
