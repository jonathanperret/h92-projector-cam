//! Letters by sound, each by itself: what the app `chat` makes of the microphone's samples, and the tones that it sends. Without
//! the camera, so that the test can run it on the computer. `tools/letters/phone/decoder.js` holds the same code.
//!
//! - One tone at a time, in slots of the same length. There are 16 tones, in two sets of 8 that take turns, so that the echo of
//!   one slot is not taken for the tone of the next.
//! - A letter is a start mark of 6 tones, 5 tones for its 6 bits, and a slot of silence.
//! - The 5 tones are the values at five places of a line over the field of 8 elements: two letters have one tone in common at
//!   most. The letter is chosen by all five together. If a second one is nearly as good, it is damaged.
//! - Or as a stream: another mark for a whole line, then 5 tones for each letter without a pause, up to the new line. It ends
//!   too when several letters in a row are damaged, [`POOR`].
//! - The lowest tone is at one of [`SHIFTS`] places, and the slots have one of the lengths [`SLOTS`]. The mark of each letter
//!   tells which: all are looked for at the same time.
//! - Slots of 30 ms and more are heard at every place, by a Fourier transform each 10 ms. The shorter ones only with 18187.5 Hz as
//!   the lowest tone, whose 16 tones are measured one by one each 2.5 ms.
//! - An echo in a slow letter can look like the mark of a fast one. Of marks and letters that overlap, the one with the most energy,
//!   and the least beside it, is right: [`Mark::score`]. A letter is told at
//!   once, and taken back if a better mark shows it to be an echo, within the time of the slowest mark, [`HOLD`].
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
/// Time is counted in ticks of 2.5 ms; a block is so many of them
const BLOCK: usize = 4;
/// Lengths of a slot, in ticks. The first [`FAST`] are the ones for the highest place only, and the last of these, from
/// [`STREAM`] on, are streams, with the lengths and windows of the first
const SLOTS: [usize; 11] = [2, 4, 6, 8, 2, 4, 12, 16, 24, 36, 48];
const FAST: usize = 6;
const STREAM: usize = 4;
/// How many ticks of a slot count
const WINDOWS: [usize; 11] = [2, 3, 5, 7, 2, 3, 8, 12, 20, 32, 44];
const MARK: [usize; 6] = [2, 5, 7, 0, 4, 3];
const STREAM_MARK: [usize; 6] = [6, 1, 3, 5, 0, 2];
/// So many damaged letters in a row, or letters in all, end a stream
const POOR: usize = 4;
const LINE: usize = 300;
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
/// Ticks in the window in which the noise is measured
const NOISE_WINDOW: usize = 20;
/// The largest factor for the noise: that for an amplitude of 1
const MOST: u32 = 16 << 24;
/// Blocks, or ticks for the short slots, for which sums are kept: more than the longest window; and more than the longest mark
const KEPT: usize = 16;
const AHEAD_OF_NOW: usize = 64;

/// Ticks after which a letter stays: until then the mark of the slowest kind may show that it was a part of a slower letter
const HOLD: usize = 6 * 48;

/// What was heard
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heard {
    /// `None`: damaged
    pub letter: Option<u8>,
    /// The lowest tone, in tenths of a hertz
    pub lowest: u32,
    pub slot_ms: u32,
    pub stream: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    Letter(Heard),
    /// So many of the last letters were none: echoes in a slower one, or noise after a stream that was stopped
    Back(usize),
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

/// The shares and the strength of a mark, as far as they are known
type Sums = (u32, u32);

/// A mark that seems to end with a tick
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
/// A letter that was told, and may be taken back
struct Held {
    damaged: bool,
    score: f32,
    end: usize,
}
/// A letter under way
struct Letter {
    mark: Mark,
    place: usize,
    /// The last tick of the slot at this place
    end: usize,
    /// Of the shares, for each letter
    sums: Vec<u32>,
    /// In a stream: the letters before this one, and how many of the last ones were damaged
    number: usize,
    poor: usize,
}

/// The 16 tones of the highest place, for the short slots
struct Highest {
    phases: [u32; 16],
    steps: [u32; 16],
    /// As in [`Decoder`], but for ticks
    sums: [[Complex; 16]; KEPT],
    marks: [[Sums; FAST]; AHEAD_OF_NOW],
}

pub struct Decoder {
    sine: Box<[i16; 1024]>,
    millihertz: u64,
    /// The last two samples; those of the block under way, without what is low in them
    before: [i32; 2],
    block: Vec<i32>,
    /// How many ticks are over; the samples of the block before this tick, and up to its end; and all up to its end
    ticks: usize,
    begin: usize,
    end: usize,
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
    /// For the blocks to come: the marks that would end there
    marks: Vec<[[Sums; SHIFTS]; SLOTS.len() - FAST]>,
    highest: Box<Highest>,
    best: Option<Mark>,
    letter: Option<Letter>,
    held: Vec<Held>,
    told: Vec<Told>,
    /// No mark begins before this tick
    earliest: usize,
}

impl Decoder {
    /// For so many thousandths of samples a second.
    pub fn new(millihertz: u64) -> Decoder {
        let tone = |i: usize| STEP * (FIRST_TONE + i) as u64;
        let step = |i: usize| ((tone(i) << 32) / millihertz) as u32;
        let first = millihertz / 400_000;
        Decoder {
            sine: Box::new(sine()),
            millihertz,
            before: [0; 2],
            block: Vec::with_capacity(512),
            ticks: 0,
            begin: 0,
            end: first as usize,
            samples: first,
            z: Box::new([(0, 0); 512]),
            bins: core::array::from_fn(|i| ((tone(i) * 1024 + millihertz / 2) / millihertz) as usize),
            phases: [0; TONES],
            steps: core::array::from_fn(step),
            sums: Box::new([[(0, 0); TONES]; KEPT]),
            factors: [MOST; TONES],
            first: [0; TONES],
            marks: alloc::vec![[[(0, 0); SHIFTS]; SLOTS.len() - FAST]; AHEAD_OF_NOW],
            highest: Box::new(Highest {
                phases: [0; 16],
                steps: core::array::from_fn(|i| step(TONES - 16 + i)),
                sums: [[(0, 0); 16]; KEPT],
                marks: [[(0, 0); FAST]; AHEAD_OF_NOW],
            }),
            best: None,
            letter: None,
            held: Vec::new(),
            told: Vec::new(),
            earliest: BLOCK * (SETTLE + FIRST),
        }
    }
    /// Takes the next samples. `tell` gets each letter, at once.
    pub fn add(&mut self, samples: &[i16], mut tell: impl FnMut(Told)) {
        for s in samples {
            let x = *s as i32;
            let [a, b] = self.before;
            self.before = [x, a];
            // Two differences: little is left of voices and hum, which would reach the high tones; the noise at 3 kHz, 28 dB
            // lower than at 20 kHz then, is still more than what the high noise adds there
            self.block.push(x - 2 * a + b);
            if self.block.len() == self.end {
                self.tick_over();
                let now = self.ticks;
                self.held.retain(|h| now < h.end + HOLD);
                self.told.drain(..).for_each(&mut tell);
                self.ticks += 1;
                self.begin = self.end;
                if self.ticks.is_multiple_of(BLOCK) {
                    self.block.clear();
                    self.begin = 0;
                }
                let ends = (self.ticks as u64 + 1) * self.millihertz / 400_000;
                self.end = self.begin + (ends - self.samples) as usize;
                self.samples = ends;
            }
        }
    }
    /// What was heard up to now is over. For when samples were left out, while the camera played.
    pub fn restart(&mut self) {
        self.held.clear();
        (self.best, self.letter) = (None, None);
        self.earliest = self.earliest.max(self.ticks + NOISE_WINDOW);
    }

    fn tick_over(&mut self) {
        let now = self.ticks;
        self.add_highest_tones();
        let block_over = now % BLOCK == BLOCK - 1;
        if block_over {
            self.add_tones();
            let block = now / BLOCK;
            if (SETTLE..SETTLE + FIRST).contains(&block) {
                self.first_noise(block + 1 == SETTLE + FIRST);
            }
        }
        if now < BLOCK * (SETTLE + FIRST) {
            return;
        }
        for slot in 0..STREAM {
            let new = &self.highest.sums[now % KEPT];
            let old = &self.highest.sums[(now + KEPT - WINDOWS[slot]) % KEPT];
            let e: [u32; 16] = energies(new, old, &self.factors[TONES - 16..], WINDOWS[slot]);
            let kinds = [(slot, &MARK), (slot + STREAM, &STREAM_MARK)];
            for (slot, mark) in kinds.into_iter().filter(|(slot, _)| *slot < FAST) {
                for (i, sums) in mark_parts(&e, mark).into_iter().enumerate() {
                    let end = now + SLOTS[slot] * (MARK.len() - 1 - i);
                    let (share, strength) = &mut self.highest.marks[end % AHEAD_OF_NOW][slot];
                    (*share, *strength) = (*share + sums.0, *strength + sums.1);
                }
                self.slot_over(slot, &e);
            }
        }
        if block_over {
            self.block_over(now / BLOCK);
        }
        let marks = core::mem::take(&mut self.highest.marks[now % AHEAD_OF_NOW]);
        for (slot, sums) in marks.iter().enumerate() {
            self.consider(slot, SHIFTS - 1, *sums);
        }
        self.begin_letter();
    }
    /// Adds the amplitudes of the highest 16 tones in the tick to their sums.
    fn add_highest_tones(&mut self) {
        let (now, sine, h) = (self.ticks, &*self.sine, &mut *self.highest);
        let before = h.sums[(now + KEPT - 1) % KEPT];
        for (tone, sum) in h.sums[now % KEPT].iter_mut().enumerate() {
            let (mut phase, step) = (h.phases[tone], h.steps[tone]);
            let (mut re, mut im) = (0i64, 0i64);
            for s in &self.block[self.begin..] {
                let i = (phase >> 22) as usize;
                re += *s as i64 * sine[(i + 256) & 1023] as i64;
                im -= *s as i64 * sine[i & 1023] as i64;
                phase = phase.wrapping_add(step);
            }
            h.phases[tone] = phase;
            let (re, im) = ((re >> 14) as i32, (im >> 14) as i32);
            *sum = (before[tone].0.wrapping_add(re), before[tone].1.wrapping_add(im));
        }
    }

    /// Adds the amplitudes of all tones in the block to the sums: by one transform of 1024 samples, the block and zeros. A tone is at
    /// most half a place, 23 Hz, from one of the transform: 0.8 dB are lost at most.
    fn add_tones(&mut self) {
        let (now, sine) = (self.ticks / BLOCK, &*self.sine);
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
    /// The energies of all tones in so many ticks, whole blocks, up to now.
    fn energies(&self, window: usize) -> [u32; TONES] {
        let now = self.ticks / BLOCK;
        let old = &self.sums[(now + KEPT - window / BLOCK) % KEPT];
        energies(&self.sums[now % KEPT], old, &self.factors, window)
    }

    fn block_over(&mut self, block: usize) {
        let noise = self.energies(NOISE_WINDOW);
        for (factor, e) in self.factors.iter_mut().zip(noise) {
            // Follows the median, which tones that come and go hardly move: tenfold in energy in 8 s
            let change = (*factor >> 9) - (*factor >> 11) + 1;
            *factor = if e > 256 {
                (*factor - change).max(16)
            } else {
                (*factor + change).min(MOST)
            };
        }
        for slot in FAST..SLOTS.len() {
            let e = self.energies(WINDOWS[slot]);
            for shift in 0..SHIFTS {
                let e = e[SHIFT * shift..][..16].try_into().unwrap_or(&[0; 16]);
                for (i, sums) in mark_parts(e, &MARK).into_iter().enumerate() {
                    let end = block + SLOTS[slot] / BLOCK * (MARK.len() - 1 - i);
                    let (share, strength) = &mut self.marks[end % AHEAD_OF_NOW][slot - FAST][shift];
                    (*share, *strength) = (*share + sums.0, *strength + sums.1);
                }
            }
            if let Some(shift) = self.letter.as_ref().map(|l| l.mark.shift) {
                self.slot_over(slot, &e[SHIFT * shift..][..16]);
            }
        }
        for slot in FAST..SLOTS.len() {
            for shift in 0..SHIFTS {
                let sums = &mut self.marks[block % AHEAD_OF_NOW][slot - FAST][shift];
                let sums = core::mem::take(sums);
                self.consider(slot, shift, sums);
            }
        }
    }

    /// The mean energy of the first blocks.
    fn first_noise(&mut self, last: bool) {
        let now = self.ticks / BLOCK;
        let new = &self.sums[now % KEPT];
        let old = &self.sums[(now + KEPT - NOISE_WINDOW / BLOCK) % KEPT];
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

    /// The best mark so far may be this one, which would end now. Goes on while a letter is under way.
    fn consider(&mut self, slot: usize, shift: usize, (share, strength): Sums) {
        if share <= MARK_SUM || self.ticks < self.earliest + SLOTS[slot] * MARK.len() {
            return;
        }
        let mark = Mark {
            slot,
            shift,
            share,
            strength,
            end: self.ticks,
        };
        let (score, begin) = (mark.score(), mark.begin());
        let under_way = self.letter.as_ref().map(|l| l.mark);
        let better = [self.best, under_way].iter().flatten().all(|o| score > o.score());
        if better && !self.held.iter().any(|h| h.end > begin && h.score >= score) {
            self.best = Some(mark);
        }
    }
    fn begin_letter(&mut self) {
        if let Some(mark) = self.best.filter(|m| self.ticks >= m.end + SLOTS[m.slot] / 2) {
            self.best = None;
            // They are in the order of their ends
            let good = self.held.iter().take_while(|h| h.end <= mark.begin()).count();
            self.take_back(good);
            self.letter = Some(Letter {
                mark,
                place: 0,
                end: mark.end + SLOTS[mark.slot],
                sums: alloc::vec![0; 64],
                number: 0,
                poor: 0,
            });
        }
    }

    /// All but the first ones of those that are held.
    fn take_back(&mut self, good: usize) {
        let back = self.held.len() - good;
        if back > 0 {
            self.held.truncate(good);
            self.told.push(Told::Back(back));
        }
    }

    /// Perhaps the end of a slot of the letter under way, with the energies of the 16 tones in the window for this kind.
    fn slot_over(&mut self, slot: usize, e: &[u32]) {
        let Some(l) = self.letter.as_mut() else { return };
        if (l.mark.slot, l.end) != (slot, self.ticks) {
            return;
        }
        let Letter {
            mark, place, end, sums, ..
        } = l;
        let set = e[(*place + l.number * PLACES) % 2..].iter().step_by(2).take(8);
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
        let (mark, stream) = (*mark, (STREAM..FAST).contains(&slot));
        if stream {
            l.poor = if clear { 0 } else { l.poor + 1 };
            l.number += 1;
            l.place = 0;
            l.sums.fill(0);
        }
        let poor = l.poor == POOR;
        if !stream || poor || LETTERS[best] == b'\n' || l.number == LINE {
            self.letter = None;
        }
        if poor {
            // The sender has stopped, and these were none
            let good = self.held.iter().rposition(|h| !h.damaged);
            self.take_back(good.map_or(0, |i| i + 1));
            return;
        }
        // Noise alone looks like a weak mark now and then
        if clear || mark.share > SURE {
            self.told.push(Told::Letter(Heard {
                letter: clear.then_some(LETTERS[best]),
                lowest: (STEP * (FIRST_TONE + SHIFT * mark.shift) as u64 / 100) as u32,
                slot_ms: 5 * SLOTS[mark.slot] as u32 / 2,
                stream,
            }));
            self.held.push(Held {
                damaged: !clear,
                score: mark.score(),
                end: self.ticks,
            });
        }
    }
}

/// The energy of each tone between two sums, as a multiple of the noise, with 8 bits of fraction.
fn energies<const N: usize>(new: &[Complex; N], old: &[Complex; N], factors: &[u32], window: usize) -> [u32; N] {
    // The noise has as much more energy as the window is longer
    let by_window = ((NOISE_WINDOW << 16) / window) as u64;
    core::array::from_fn(|i| {
        let part = |new: i32, old: i32| {
            let part = (new.wrapping_sub(old) as i64 * factors[i] as i64) >> 24;
            part.clamp(-2048, 2048) as i32
        };
        let (re, im) = (part(new[i].0, old[i].0), part(new[i].1, old[i].1));
        (((re * re + im * im) as u64 * by_window) >> 16) as u32
    })
}
/// What a window adds to a mark, if it is that of the first, second and so on of its tones.
fn mark_parts(e: &[u32; 16], mark: &[usize; 6]) -> [Sums; 6] {
    // The factor from energies to shares, for each set
    let factor = [0, 1].map(|set| {
        let sum: u32 = e[set..].iter().step_by(2).sum();
        (1u32 << 31) / (sum + 1)
    });
    core::array::from_fn(|i| {
        let energy = e[2 * mark[i] + i % 2];
        (((energy as u64 * factor[i % 2] as u64) >> 15) as u32, energy)
    })
}

/// Samples a second of what is sent
pub const RATE: u32 = 48_000;
/// The largest amplitude: full scale
pub const CEILING: u32 = 32_767;
/// How letters are sent
#[derive(Clone, Copy)]
pub struct Pace {
    pub slot_ms: u32,
    pub stream: bool,
}
impl Pace {
    /// How long a letter lasts, in ms: with its mark and silence if it has them
    pub fn letter_ms(self) -> u32 {
        let slots = if self.stream { PLACES } else { MARK.len() + PLACES + 1 };
        slots as u32 * self.slot_ms
    }
}

/// The samples of a line, which ends with a new line, with 18187.5 Hz as the lowest tone.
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
    /// For an output of `rate` samples a second
    pub fn new(text: &[u8], Pace { slot_ms, stream }: Pace, amplitude: u32, rate: u32) -> Player {
        let step = |(slot, value): (usize, usize)| {
            let tone = FIRST_TONE + SHIFT * (SHIFTS - 1) + 2 * value + slot % 2;
            (((STEP * tone as u64) << 32) / (rate as u64 * 1000)) as u32
        };
        let values = |c: &u8| {
            let n = LETTERS.iter().position(|l| l == c).unwrap_or(0);
            (0..PLACES).map(move |p| value(n, p))
        };
        let steps = if stream {
            let all = STREAM_MARK.into_iter().chain(text.iter().flat_map(values));
            all.enumerate().map(step).chain([0; 4]).collect()
        } else {
            let letter = |c| MARK.into_iter().chain(values(c)).enumerate().map(step).chain([0]);
            text.iter().flat_map(letter).collect()
        };
        Player {
            steps,
            length: (slot_ms * rate / 1000) as usize,
            fade: (slot_ms.min(60) * rate / 6000) as usize,
            amplitude: amplitude.min(CEILING) as i64,
            slot: 0,
            at: 0,
        }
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
            *s = ((whole + (1 << 44)) >> 45).clamp(-32_767, 32_767) as i16;
            self.at += 1;
            if self.at == self.length {
                (self.slot, self.at) = (self.slot + 1, 0);
            }
        }
        true
    }
}
