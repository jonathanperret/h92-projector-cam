//! Letters by sound, each by itself: what the app `chat` makes of the microphone's samples, and the tones that it sends. Without
//! the camera, so that the test can run it on the computer. `tools/letters/phone/decoder.js` holds the same code.
//!
//! - One tone at a time, in slots of the same length. There are 16 tones, in two sets of 8 that take turns, so that the echo of
//!   one slot is not taken for the tone of the next.
//! - A letter is a start mark of 6 tones, 5 tones for its 6 bits, and a slot of silence.
//! - The 5 tones are the values at five places of a line over the field of 8 elements: two letters have one tone in common at
//!   most. The letter is chosen by all five together. If a second one is nearly as good, it is damaged.
//! - The lowest tone is at one of [`SHIFTS`] places, and the slots have one of the lengths [`SLOTS`]. The mark of each letter
//!   tells which: all are looked for at the same time.
//! - An echo in a slow letter can look like the mark of a fast one. Of marks and letters that overlap, the one with the most energy,
//!   and the least beside it, is right: [`Mark::score`]. So a letter waits for as long as the slowest mark lasts, [`HOLD`].
use alloc::boxed::Box;
use alloc::vec::Vec;

/// In the order of their numbers
pub const LETTERS: &[u8; 64] = b" ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,:;!?'\"-+*/=()@#%&_<>$[]|\n";
/// Thousandths of a hertz: all tones are multiples of it
const STEP: u64 = 187_500;
/// The lowest tone of all, 3187.5 Hz, in such steps
const FIRST_TONE: usize = 17;
/// Places for the lowest tone, 750 Hz from each other, up to 18187.5 Hz
pub const SHIFTS: usize = 21;
const SHIFT: usize = 4;
const TONES: usize = SHIFT * (SHIFTS - 1) + 16;
/// Lengths of a slot, in blocks of 10 ms. All but one block of it count
pub const SLOTS: [usize; 5] = [3, 4, 6, 9, 12];
const MARK: [usize; 6] = [2, 5, 7, 0, 4, 3];
const PLACES: usize = 5;
/// 1 as a share: of a tone in the energy of its set
const WHOLE: u32 = 1 << 16;
/// The sum of the shares of a mark's tones, at least; and that of a mark after which a damaged letter is worth telling
const MARK_SUM: u32 = 6 * WHOLE / 100 * 42;
const SURE: u32 = 6 * WHOLE / 100 * 58;
/// By how much the best letter must be ahead of the second best, in the sum of five shares
const AHEAD: u32 = WHOLE / 10 * 8;
/// Blocks left out at the start, while the converter settles, and those that then give the first idea of the noise
const SETTLE: usize = 50;
const FIRST: usize = 100;
/// Blocks in the window in which the noise is measured
const NOISE_WINDOW: usize = 5;
/// The largest factor for the noise: that for an amplitude of 1
const MOST: u32 = 16 << 24;
/// Blocks for which sums are kept: more than the longest window; and more than the longest mark
const KEPT: usize = 16;
const AHEAD_OF_NOW: usize = 64;

/// Blocks that a letter waits: the mark of the slowest kind may show that it was a part of a slower letter
const HOLD: usize = 6 * 12;

/// What was heard
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heard {
    /// `None`: damaged
    pub letter: Option<u8>,
    /// The lowest tone, in tenths of a hertz
    pub lowest: u32,
    pub slot_ms: u32,
}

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

/// The sine of `phase`, of which 2^32 are a whole turn, with 30 bits of fraction; right to 0.0002.
fn precise_sine(phase: u32) -> i64 {
    const ONE: i64 = 1 << 30;
    let x = phase as i32 as i64;
    // In quarter turns, from -1 to 1
    let x = if x.abs() > ONE { x.signum() * 2 * ONE - x } else { x };
    let times = |a: i64, b: i64| (a * b) >> 30;
    let mut sum = -5_026_948;
    for term in [85_569_286, -693_598_668, 1_686_629_713] {
        sum = term + times(times(x, x), sum);
    }
    times(x, sum)
}
/// The sine of a whole turn, with 14 bits of fraction.
fn sine() -> [i16; 1024] {
    core::array::from_fn(|i| (precise_sine((i as u32) << 22) >> 16) as i16)
}

type Complex = (i32, i32);

/// Turns `z` back by `turn`, of which 1024 are a whole turn.
#[inline(always)]
fn turned((re, im): Complex, sine: &[i16; 1024], turn: usize) -> Complex {
    let (c, s) = (sine[(turn + 256) & 1023] as i64, sine[turn & 1023] as i64);
    let (re, im) = (re as i64, im as i64);
    (((re * c + im * s) >> 14) as i32, ((im * c - re * s) >> 14) as i32)
}

/// The Fourier transform, in place, of 512 numbers.
fn transform(z: &mut [Complex; 512], sine: &[i16; 1024]) {
    for i in 0..512usize {
        let j = i.reverse_bits() >> (usize::BITS - 9);
        if i < j {
            z.swap(i, j);
        }
    }
    let mut half = 1;
    while half < 512 {
        for part in z.chunks_exact_mut(2 * half) {
            let (low, high) = part.split_at_mut(half);
            for (k, (a, b)) in low.iter_mut().zip(high).enumerate() {
                let t = if k == 0 { *b } else { turned(*b, sine, k * (512 / half)) };
                (*a, *b) = ((a.0 + t.0, a.1 + t.1), (a.0 - t.0, a.1 - t.1));
            }
        }
        half *= 2;
    }
}

/// A mark that seems to end with a block
#[derive(Clone, Copy)]
struct Mark {
    slot: usize,
    shift: usize,
    share: u32,
    strength: u32,
    end: usize,
}
impl Mark {
    fn score(&self) -> f32 {
        let share = self.share as f32 / (6 * WHOLE) as f32;
        self.strength as f32 * share * share * share
    }
    fn begin(&self) -> usize {
        self.end - MARK.len() * SLOTS[self.slot]
    }
}
/// A letter that is over, but waits
struct Held {
    heard: Heard,
    score: f32,
    end: usize,
}
/// A letter under way
struct Letter {
    mark: Mark,
    place: usize,
    /// The last block of the slot at this place
    end: usize,
    /// Of the shares, for each letter
    sums: Vec<u32>,
}

pub struct Decoder {
    sine: Box<[i16; 1024]>,
    millihertz: u64,
    /// The last two samples; those of the block under way, without what is low in them
    before: [i32; 2],
    block: Vec<i32>,
    /// How many blocks are over; the samples of this one, and those up to its end
    blocks: usize,
    length: usize,
    samples: u64,
    z: Box<[Complex; 512]>,
    /// For each tone: the place in the transform, and the phase now and its step
    bins: [usize; TONES],
    phases: [u32; TONES],
    steps: [u32; TONES],
    /// Sums of the tones' amplitudes since the start, which may overflow: only differences count
    sums: Box<[[Complex; TONES]; KEPT]>,
    /// From the tones' amplitudes to multiples of the noise's, with 24 bits of fraction, times 16
    factors: [u32; TONES],
    first: [u64; TONES],
    /// For the blocks to come: the shares and the strengths of the marks that would end there, as far as they are known
    marks: Vec<[[(u32, u32); SHIFTS]; SLOTS.len()]>,
    best: Option<Mark>,
    letter: Option<Letter>,
    held: Vec<Held>,
    /// No mark begins before this block
    earliest: usize,
}

impl Decoder {
    /// For so many thousandths of samples a second.
    pub fn new(millihertz: u64) -> Decoder {
        let tone = |i: usize| STEP * (FIRST_TONE + i) as u64;
        Decoder {
            sine: Box::new(sine()),
            millihertz,
            before: [0; 2],
            block: Vec::with_capacity(512),
            blocks: 0,
            length: (millihertz / 100_000) as usize,
            samples: millihertz / 100_000,
            z: Box::new([(0, 0); 512]),
            bins: core::array::from_fn(|i| ((tone(i) * 1024 + millihertz / 2) / millihertz) as usize),
            phases: [0; TONES],
            steps: core::array::from_fn(|i| ((tone(i) << 32) / millihertz) as u32),
            sums: Box::new([[(0, 0); TONES]; KEPT]),
            factors: [MOST; TONES],
            first: [0; TONES],
            marks: alloc::vec![[[(0, 0); SHIFTS]; SLOTS.len()]; AHEAD_OF_NOW],
            best: None,
            letter: None,
            held: Vec::new(),
            earliest: SETTLE + FIRST,
        }
    }
    /// Takes the next samples. `tell` gets each letter.
    pub fn add(&mut self, samples: &[i16], mut tell: impl FnMut(Heard)) {
        for s in samples {
            let x = *s as i32;
            let [a, b] = self.before;
            self.before = [x, a];
            // Two differences: little is left of voices and hum, which would reach the high tones; the noise at 3 kHz, 28 dB
            // lower than at 20 kHz then, is still more than what the high noise adds there
            self.block.push(x - 2 * a + b);
            if self.block.len() == self.length {
                self.block_over();
                let now = self.blocks;
                self.held.retain(|h| {
                    let over = now >= h.end + HOLD;
                    if over {
                        tell(h.heard);
                    }
                    !over
                });
                self.blocks += 1;
                let ends = (self.blocks as u64 + 1) * self.millihertz / 100_000;
                self.length = (ends - self.samples) as usize;
                self.samples = ends;
                self.block.clear();
            }
        }
    }

    /// What was heard up to now is over. For when samples were left out, while the camera played.
    pub fn restart(&mut self) {
        self.held.clear();
        (self.best, self.letter) = (None, None);
        self.earliest = self.earliest.max(self.blocks + NOISE_WINDOW);
    }

    /// Adds the amplitudes of all tones in the block to the sums: by one transform of 1024 samples, the block and zeros. A tone is at
    /// most half a place, 23 Hz, from one of the transform: 0.8 dB are lost at most.
    fn add_tones(&mut self) {
        let (now, sine) = (self.blocks, &*self.sine);
        self.z.fill((0, 0));
        for (z, pair) in self.z.iter_mut().zip(self.block.chunks(2)) {
            *z = (pair[0], pair.get(1).copied().unwrap_or(0));
        }
        transform(&mut self.z, sine);
        let before = self.sums[(now + KEPT - 1) % KEPT];
        let length = self.block.len() as u32;
        for (tone, sum) in self.sums[now % KEPT].iter_mut().enumerate() {
            let bin = self.bins[tone];
            // The even samples were the real part, the odd ones the imaginary part
            let (a, b) = (self.z[bin], self.z[512 - bin]);
            let even = ((a.0 + b.0) >> 1, (a.1 - b.1) >> 1);
            let odd = turned(((a.1 + b.1) >> 1, (b.0 - a.0) >> 1), sine, bin);
            let all = (even.0 + odd.0, even.1 + odd.1);
            let part = turned(all, sine, (self.phases[tone] >> 22) as usize);
            *sum = (before[tone].0.wrapping_add(part.0), before[tone].1.wrapping_add(part.1));
            self.phases[tone] = self.phases[tone].wrapping_add(self.steps[tone].wrapping_mul(length));
        }
    }
    /// The energy of each tone in the last blocks, as a multiple of the noise, with 8 bits of fraction.
    fn energies(&self, window: usize) -> [u32; TONES] {
        let new = &self.sums[self.blocks % KEPT];
        let old = &self.sums[(self.blocks + KEPT - window) % KEPT];
        // The noise has as much more energy as the window is longer
        let by_window = ((NOISE_WINDOW << 16) / window) as u64;
        core::array::from_fn(|i| {
            let part = |new: i32, old: i32| {
                let part = (new.wrapping_sub(old) as i64 * self.factors[i] as i64) >> 24;
                part.clamp(-2048, 2048) as i32
            };
            let (re, im) = (part(new[i].0, old[i].0), part(new[i].1, old[i].1));
            (((re * re + im * im) as u64 * by_window) >> 16) as u32
        })
    }

    fn block_over(&mut self) {
        self.add_tones();
        let now = self.blocks;
        if now < SETTLE {
            return;
        }
        if now < SETTLE + FIRST {
            self.first_noise(now + 1 == SETTLE + FIRST);
            return;
        }
        let energies = self.energies(NOISE_WINDOW);
        for (factor, e) in self.factors.iter_mut().zip(energies) {
            // Follows the median, which tones that come and go hardly move: tenfold in energy in 8 s
            let change = (*factor >> 9) - (*factor >> 11) + 1;
            *factor = if e > 256 {
                (*factor - change).max(16)
            } else {
                (*factor + change).min(MOST)
            };
        }
        for (slot, blocks) in SLOTS.iter().enumerate() {
            let e = self.energies(blocks - 1);
            self.add_to_marks(slot, &e);
            if self
                .letter
                .as_ref()
                .is_some_and(|l| l.mark.slot == slot && l.end == now)
            {
                self.slot_over(&e);
            }
        }
        self.look_for_mark();
        self.marks[now % AHEAD_OF_NOW] = [[(0, 0); SHIFTS]; SLOTS.len()];
    }

    /// The mean energy of the first blocks.
    fn first_noise(&mut self, last: bool) {
        let new = &self.sums[self.blocks % KEPT];
        let old = &self.sums[(self.blocks + KEPT - NOISE_WINDOW) % KEPT];
        for tone in 0..TONES {
            let re = new[tone].0.wrapping_sub(old[tone].0) as i64;
            let im = new[tone].1.wrapping_sub(old[tone].1) as i64;
            self.first[tone] += (re * re + im * im) as u64 / FIRST as u64;
            if last {
                let amplitude = self.first[tone].isqrt().max(1);
                self.factors[tone] = (((16u64 << 24) / amplitude) as u32).clamp(16, MOST);
            }
        }
    }

    /// The window that ends now can be that of any tone of a mark.
    fn add_to_marks(&mut self, slot: usize, e: &[u32; TONES]) {
        for shift in 0..SHIFTS {
            let e = &e[SHIFT * shift..][..16];
            // The factor from energies to shares, for each set
            let factor = [0, 1].map(|set| {
                let sum: u32 = e[set..].iter().step_by(2).sum();
                (1u32 << 31) / (sum + 1)
            });
            for (i, value) in MARK.iter().enumerate() {
                let end = self.blocks + SLOTS[slot] * (MARK.len() - 1 - i);
                let energy = e[2 * value + i % 2];
                let (share, strength) = &mut self.marks[end % AHEAD_OF_NOW][slot][shift];
                *share += ((energy as u64 * factor[i % 2] as u64) >> 15) as u32;
                *strength += energy;
            }
        }
    }
    /// Goes on while a letter is under way.
    fn look_for_mark(&mut self) {
        let now = self.blocks;
        for (slot, shifts) in self.marks[now % AHEAD_OF_NOW].iter().enumerate() {
            if now < self.earliest + SLOTS[slot] * MARK.len() {
                continue;
            }
            for (shift, (share, strength)) in shifts.iter().enumerate() {
                if *share <= MARK_SUM {
                    continue;
                }
                let mark = Mark {
                    slot,
                    shift,
                    share: *share,
                    strength: *strength,
                    end: now,
                };
                let score = mark.score();
                let other = self.best.or(self.letter.as_ref().map(|l| l.mark));
                let better = other.is_none_or(|o| score > o.score())
                    && self.letter.as_ref().is_none_or(|l| score > l.mark.score());
                let begin = mark.begin();
                if better && !self.held.iter().any(|h| h.end > begin && h.score >= score) {
                    self.best = Some(mark);
                }
            }
        }
        if let Some(mark) = self.best.filter(|m| now >= m.end + SLOTS[m.slot] / 2) {
            self.best = None;
            self.held.retain(|h| h.end <= mark.begin());
            self.letter = Some(Letter {
                mark,
                place: 0,
                end: mark.end + SLOTS[mark.slot],
                sums: alloc::vec![0; 64],
            });
        }
    }

    /// The end of a slot of a letter, with the energies in its window.
    fn slot_over(&mut self, e: &[u32; TONES]) {
        let Some(Letter { mark, place, end, sums }) = self.letter.as_mut() else {
            return;
        };
        let set = e[SHIFT * mark.shift..][*place % 2..].iter().step_by(2).take(8);
        let sum = set.clone().map(|e| *e as u64).sum::<u64>() + 1;
        let shares: Vec<u32> = set.map(|e| (*e as u64 * WHOLE as u64 / sum) as u32).collect();
        for (letter, sum) in sums.iter_mut().enumerate() {
            *sum += shares[value(letter, *place)];
        }
        (*end, *place) = (*end + SLOTS[mark.slot], *place + 1);
        if *place < PLACES {
            return;
        }
        let best = (0..64).fold(0, |b, i| if sums[i] > sums[b] { i } else { b });
        let clear = (0..64).all(|i| i == best || sums[best] - sums[i] > AHEAD);
        let mark = *mark;
        self.letter = None;
        // Noise alone looks like a weak mark now and then
        if clear || mark.share > SURE {
            self.held.push(Held {
                heard: Heard {
                    letter: clear.then_some(LETTERS[best]),
                    lowest: (STEP * (FIRST_TONE + SHIFT * mark.shift) as u64 / 100) as u32,
                    slot_ms: 10 * SLOTS[mark.slot] as u32,
                },
                score: mark.score(),
                end: self.blocks,
            });
        }
    }
}

/// Samples a second of what is sent
pub const RATE: u32 = 48_000;
/// The largest amplitude, whatever the caller asks for: -10 dB of full scale
pub const CEILING: u32 = 10_362;
/// Slots in a letter: the mark, the letter, silence
const LETTER: usize = MARK.len() + PLACES + 1;

/// The samples of letters, one after the other, with 18187.5 Hz as the lowest tone.
pub struct Player {
    /// The step of the phase in each slot; 0 is silence
    steps: Vec<u32>,
    length: usize,
    /// Of the raised-cosine edges of a slot: a sixth of it, 10 ms at most
    fade: usize,
    amplitude: i64,
    slot: usize,
    at: usize,
}
impl Player {
    pub fn new(text: &[u8], slot_ms: u32, amplitude: u32) -> Player {
        let step = |(slot, value): (usize, usize)| {
            let tone = FIRST_TONE + SHIFT * (SHIFTS - 1) + 2 * value + slot % 2;
            (((STEP * tone as u64) << 32) / (RATE as u64 * 1000)) as u32
        };
        let letter = |c: &u8| {
            let n = LETTERS.iter().position(|l| l == c).unwrap_or(0);
            let values = MARK.into_iter().chain((0..PLACES).map(move |p| value(n, p)));
            values.enumerate().map(step).chain([0])
        };
        Player {
            steps: text.iter().flat_map(letter).collect(),
            length: (slot_ms * RATE / 1000) as usize,
            fade: (slot_ms.min(60) * RATE / 6000) as usize,
            amplitude: amplitude.min(CEILING) as i64,
            slot: 0,
            at: 0,
        }
    }
    /// How long a letter lasts, in ms
    pub fn letter_ms(slot_ms: u32) -> u32 {
        LETTER as u32 * slot_ms
    }
    /// False with the last samples. What is behind them is left as it is: silence.
    pub fn fill(&mut self, samples: &mut [i16]) -> bool {
        for s in samples {
            let Some(step) = self.steps.get(self.slot) else {
                return false;
            };
            let edge = self.at.min(self.length - 1 - self.at).min(self.fade);
            // The square of a sine is a raised cosine
            let fade = precise_sine(((edge as u32) << 15) / self.fade as u32 * (1 << 15)) >> 15;
            let gain = (fade * fade) >> 15;
            let whole = precise_sine(step.wrapping_mul(self.at as u32)) * self.amplitude * gain;
            *s = ((whole + (1 << 44)) >> 45) as i16;
            self.at += 1;
            if self.at == self.length {
                (self.slot, self.at) = (self.slot + 1, 0);
            }
        }
        true
    }
}
