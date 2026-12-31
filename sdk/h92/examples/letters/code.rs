//! Text by sound, both ways: what the app `letters` makes of the microphone's samples, and the tones of its answers. Without the
//! camera, so that the test can run it on the computer. `tools/letters/page.html` is the other side, and holds the same code in
//! JavaScript.
//!
//! - One tone at a time, in slots of the same length. There are 16 tones, in two sets of 8 that take turns, so that the echo of
//!   one slot is not taken for the tone of the next.
//! - A frame is a start mark of 12 tones, then words of 6 bits, each of 5 tones: the values at five places of a line over the
//!   field of 8 elements. Two words have one tone in common at most. The word is chosen by all five together.
//! - The words: kind and version, number, how many letters, the letters, a CRC of 12 bits, and the check words of a Reed-Solomon
//!   code over the field of 64 elements. The words that were the least clear are computed again from the others, one fewer than
//!   there are check words at most. The CRC must then be right.
//! - Turns: the computer sends a frame of text, and then only listens. The camera plays nothing but a confirmation, [`GAP`]
//!   blocks after a whole frame. Its mark is another one, and it is of another kind, so neither side takes its own tones or their
//!   echo for the other's. The computer sends again when the longest time for a confirmation is over.
use alloc::boxed::Box;
use alloc::vec::Vec;

/// In the order of their numbers
pub const LETTERS: &[u8; 64] = b" ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,:;!?'\"-+*/=()@#%&_<>$[]|\n";
/// The most letters in a frame: 63 words in all, which is what the code allows
pub const MOST: usize = 52;
const VERSION: u8 = 1;
pub const TEXT: u8 = 0;
pub const CONFIRMATION: u8 = 1;
/// Blocks of 10 ms between a frame and its confirmation: the room's echo goes
pub const GAP: usize = 25;

const TONES: usize = 16;
/// Thousandths of a hertz
const LOWEST: u64 = 18_187_500;
const STEP: u64 = 187_500;
const PLACES: usize = 5;

/// What differs between the two ways
#[derive(Clone, Copy)]
pub struct Way {
    pub mark: [usize; 12],
    /// The length of a slot in blocks of 10 ms. All but one of them count
    pub slot: usize,
    /// How many check words
    pub checks: usize,
}
pub const TO_CAMERA: Way = Way {
    mark: [2, 7, 4, 3, 0, 5, 7, 6, 5, 1, 1, 0],
    slot: 3,
    checks: 6,
};
/// Longer slots: the camera's tones are the weaker ones at the computer
pub const TO_COMPUTER: Way = Way {
    mark: [5, 0, 7, 1, 6, 4, 0, 2, 3, 3, 4, 7],
    slot: 6,
    checks: 2,
};

/// The product in the field of 8 elements, where x^3 = x + 1.
fn times(a: usize, b: usize) -> usize {
    let p = (a * (b & 1)) ^ ((a << 1) * (b >> 1 & 1)) ^ ((a << 2) * (b >> 2 & 1));
    let p = p ^ (0b10110 * (p >> 4 & 1));
    p ^ (0b1011 * (p >> 3 & 1))
}
/// The value, 0 to 7, of the tone of a word in a slot, counted from the end of the mark; turned from slot to slot, so that no word
/// stays on one tone.
fn value(word: usize, slot: usize) -> usize {
    (((word >> 3) ^ times(word & 7, slot % PLACES)) + 3 * slot) % 8
}
fn crc(words: &[u8]) -> u16 {
    words.iter().fold(0xFFF, |crc, w| {
        (0..6).fold(crc ^ ((*w as u16) << 6), |c, _| {
            ((c << 1) ^ ((c >> 11 & 1) * 0x80F)) & 0xFFF
        })
    })
}

/// The product in the field of 64 elements, where x^6 = x + 1.
fn product(a: u8, b: u8) -> u8 {
    (0..6).rev().fold(0, |p, bit| {
        let p = p << 1;
        p ^ (0x43 * (p >> 6)) ^ (a * (b >> bit & 1))
    })
}
/// Computes the words at the places `lost` from the others. False if what is left of the checks is then not right.
fn complete(words: &mut [u8], lost: &[usize], checks: usize) -> bool {
    lost.iter().for_each(|i| words[*i] = 0);
    // Row j: the sum of word i times x^(i * j) is 0. The last column is what the known words give
    let mut rows: Vec<Vec<u8>> = (0..checks)
        .map(|j| {
            let power = |i: usize| (0..i * j % 63).fold(1, |p, _| product(p, 2));
            let known = words.iter().enumerate();
            let known = known.fold(0, |sum, (i, w)| sum ^ product(*w, power(i)));
            lost.iter().map(|i| power(*i)).chain([known]).collect()
        })
        .collect();
    for c in 0..lost.len() {
        // Its inverse is its 62nd power. It is never 0 in such a matrix
        let inverse = (0..62).fold(1, |p, _| product(p, rows[c][c]));
        let row: Vec<u8> = rows[c].iter().map(|x| product(*x, inverse)).collect();
        for (_, other) in rows.iter_mut().enumerate().filter(|(j, _)| *j != c) {
            let by = other[c];
            other.iter_mut().zip(&row).for_each(|(x, y)| *x ^= product(*y, by));
        }
        rows[c] = row;
    }
    for (i, row) in lost.iter().zip(&rows) {
        words[*i] = row[lost.len()];
    }
    rows[lost.len()..].iter().all(|row| row[lost.len()] == 0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub kind: u8,
    pub number: u8,
    /// Numbers of [`LETTERS`]
    pub letters: Vec<u8>,
}
impl Frame {
    fn words(&self, checks: usize) -> Vec<u8> {
        let mut w = alloc::vec![self.kind << 3 | VERSION, self.number, self.letters.len() as u8];
        w.extend(&self.letters);
        let crc = crc(&w);
        w.extend([(crc >> 6) as u8, (crc & 63) as u8]);
        let end = w.len();
        w.resize(end + checks, 0);
        let lost: Vec<usize> = (end..w.len()).collect();
        complete(&mut w, &lost, checks);
        w
    }
    /// From all words of a frame, each with how clear it was.
    fn of(heard: &[(u8, f32)], checks: usize) -> Option<Frame> {
        let mut order: Vec<usize> = (0..heard.len()).collect();
        order.sort_by(|a, b| heard[*a].1.total_cmp(&heard[*b].1));
        // One check word is always left over, to see whether it fits
        (0..checks).find_map(|n| {
            let mut words: Vec<u8> = heard.iter().map(|(w, _)| *w).collect();
            let whole = complete(&mut words, &order[..n], checks);
            let end = words.len() - checks - 2;
            let right = crc(&words[..end]) == (words[end] as u16) << 6 | words[end + 1] as u16;
            let fits = words[0] & 7 == VERSION && words[2] as usize == end - 3;
            (whole && right && fits).then(|| Frame {
                kind: words[0] >> 3,
                number: words[1],
                letters: words[3..end].into(),
            })
        })
    }
}

/// The sine of `phase`, of which 2^32 are a whole turn, with 30 bits of fraction; right to 0.0002.
fn sine(phase: u32) -> i64 {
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

/// Samples a second of what is played
pub const RATE: u32 = 48_000;
/// The largest amplitude of all, whatever the caller asks for: -30 dB of full scale
pub const CEILING: u32 = 1036;
/// The samples of a frame, one after the other.
pub struct Player {
    /// The step of the phase in each slot
    steps: Vec<u32>,
    length: usize,
    /// Of the raised-cosine edges of a slot: a sixth of it, 10 ms at most
    fade: usize,
    amplitude: i64,
    slot: usize,
    at: usize,
}
impl Player {
    pub fn new(frame: &Frame, way: &Way, amplitude: u32) -> Player {
        let mark = way.mark.iter().copied();
        let words = frame.words(way.checks);
        let words = words
            .iter()
            .enumerate()
            .flat_map(|(i, w)| (0..PLACES).map(move |p| value(*w as usize, i * PLACES + p)));
        let step = |(slot, value): (usize, usize)| {
            let millihertz = LOWEST + STEP * (2 * value + slot % 2) as u64;
            ((millihertz << 32) / (RATE as u64 * 1000)) as u32
        };
        Player {
            steps: mark.chain(words).enumerate().map(step).collect(),
            length: way.slot * RATE as usize / 100,
            fade: way.slot.min(6) * RATE as usize / 600,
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
            let fade = sine(((edge as u32) << 15) / self.fade as u32 * (1 << 15)) >> 15;
            let gain = (fade * fade) >> 15;
            let whole = sine(step.wrapping_mul(self.at as u32)) * self.amplitude * gain;
            *s = ((whole + (1 << 44)) >> 45) as i16;
            self.at += 1;
            if self.at == self.length {
                (self.slot, self.at) = (self.slot + 1, 0);
            }
        }
        true
    }
}

/// The share that the mark's tones have of the energy of their sets, on average, at least
const MARK_SHARE: f32 = 0.33;
/// By how much the best word is ahead of the second best if it is clear, in the sum of five such shares
const AHEAD: f32 = 0.5;
/// The words before the letters
const HEAD: usize = 3;
/// Blocks left out at the start, while the converter settles, and those that then give the first idea of the noise
const SETTLE: usize = 50;
const FIRST: usize = 100;
/// Blocks that are kept: more than the longest mark. And more than the longest window
const KEPT: usize = 128;
const PARTS: usize = 16;

/// What was heard
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// A frame has begun
    Begin,
    Whole(Frame),
    /// It was too damaged. Only after a [`Heard::Begin`]
    Damaged,
}

/// A frame under way
struct Receiving {
    /// The last block of the slot, which is counted from the end of the mark
    end: usize,
    slot: usize,
    /// Of the shares, for each value of the word under way
    sums: [f32; 64],
    /// Each with how far it was ahead of the second best
    words: Vec<(u8, f32)>,
}

pub struct Decoder {
    way: Way,
    sine: Box<[i16; 1024]>,
    millihertz: u64,
    /// The last four samples; those of the block under way, without what is low in them
    before: [i32; 4],
    block: Vec<i32>,
    /// How many blocks are over; the samples of this one, and all up to its end
    blocks: usize,
    length: usize,
    samples: u64,
    phases: [u32; TONES],
    steps: [u32; TONES],
    /// The last blocks: the amplitudes of the tones, and their energies in the window that ends there
    parts: Box<[[(f32, f32); TONES]; PARTS]>,
    energies: Box<[[f32; TONES]; KEPT]>,
    noise: [f32; TONES],
    /// The best mark so far: how strong, and its last block
    best: Option<(f32, usize)>,
    receiving: Option<Box<Receiving>>,
    /// No mark begins before this block
    earliest: usize,
}

impl Decoder {
    /// For so many thousandths of samples a second.
    pub fn new(way: &Way, millihertz: u64) -> Decoder {
        let step = |i| (((LOWEST + STEP * i as u64) << 32) / millihertz) as u32;
        let first = millihertz / 100_000;
        Decoder {
            way: *way,
            sine: Box::new(core::array::from_fn(|i| (sine((i as u32) << 22) >> 16) as i16)),
            millihertz,
            before: [0; 4],
            block: Vec::with_capacity(512),
            blocks: 0,
            length: first as usize,
            samples: first,
            phases: [0; TONES],
            steps: core::array::from_fn(step),
            parts: Box::new([[(0.0, 0.0); TONES]; PARTS]),
            energies: Box::new([[0.0; TONES]; KEPT]),
            noise: [0.0; TONES],
            best: None,
            receiving: None,
            earliest: SETTLE + FIRST,
        }
    }
    /// Takes the next samples.
    pub fn add(&mut self, samples: &[i16], mut tell: impl FnMut(Heard)) {
        for s in samples {
            let x = *s as i32;
            let [a, b, c, d] = self.before;
            self.before = [x, a, b, c];
            // Four differences: 13 times as much at 19 kHz, and next to nothing of voices and hum
            self.block.push(x - 4 * a + 6 * b - 4 * c + d);
            if self.block.len() == self.length {
                if let Some(heard) = self.block_over() {
                    tell(heard)
                }
                self.blocks += 1;
                let samples = (self.blocks as u64 + 1) * self.millihertz / 100_000;
                self.length = (samples - self.samples) as usize;
                self.samples = samples;
                self.block.clear();
            }
        }
    }
    /// The camera plays: nothing that has begun by now, or begins in the next 100 ms, is a frame for it.
    #[allow(dead_code)] // In the test
    pub fn ignore(&mut self) {
        (self.receiving, self.best) = (None, None);
        self.earliest = self.earliest.max(self.blocks + 10);
    }

    fn block_over(&mut self) -> Option<Heard> {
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
            self.parts[now % PARTS][tone] = ((re >> 14) as f32, (im >> 14) as f32);
        }
        let window = self.way.slot - 1;
        let energies = core::array::from_fn(|tone| {
            let parts = (0..window).map(|i| self.parts[(now + PARTS - i) % PARTS][tone]);
            let (re, im) = parts.fold((0.0, 0.0), |(a, b), (re, im)| (a + re, b + im));
            re * re + im * im
        });
        self.energies[now % KEPT] = energies;
        if now < SETTLE {
            return None;
        }
        for (noise, e) in self.noise.iter_mut().zip(energies) {
            if now < SETTLE + FIRST {
                // Never 0, for a microphone that gives nothing
                *noise += e / FIRST as f32 + 1.0;
            } else {
                // Follows the median, which tones that come and go hardly move: tenfold in 8 s
                *noise *= if e > *noise { 1.003 } else { 0.997 };
            }
        }
        if self.receiving.is_some() {
            return self.receive(now);
        }
        self.look_for_mark(now);
        None
    }

    /// The share of each tone of a set in the energy of the set, in the window that ends with this block.
    fn shares(&self, block: usize, set: usize) -> [f32; 8] {
        let e = &self.energies[block % KEPT];
        let of: [f32; 8] = core::array::from_fn(|i| e[2 * i + set] / self.noise[2 * i + set]);
        let sum = of.iter().sum::<f32>() + 1e-9;
        of.map(|e| e / sum)
    }
    fn look_for_mark(&mut self, now: usize) {
        let Way { mark, slot, .. } = self.way;
        if now < self.earliest + slot * mark.len() {
            return;
        }
        let (mut share, mut strength) = (0.0, 0.0);
        for (i, value) in mark.iter().enumerate() {
            let block = now - slot * (mark.len() - 1 - i);
            share += self.shares(block, i % 2)[*value];
            let tone = 2 * value + i % 2;
            strength += self.energies[block % KEPT][tone] / self.noise[tone];
        }
        // The shares are alike for some blocks; the tones are strongest where the slots are met
        if share > MARK_SHARE * mark.len() as f32 && self.best.is_none_or(|(s, _)| strength > s) {
            self.best = Some((strength, now));
        }
        if let Some((_, end)) = self.best.filter(|(_, end)| now >= end + slot / 2) {
            self.best = None;
            self.receiving = Some(Box::new(Receiving {
                end: end + slot,
                slot: 0,
                sums: [0.0; 64],
                words: Vec::new(),
            }));
        }
    }

    fn receive(&mut self, now: usize) -> Option<Heard> {
        let mut r = self.receiving.take()?;
        if now < r.end {
            self.receiving = Some(r);
            return None;
        }
        let shares = self.shares(now, r.slot % 2);
        for (word, sum) in r.sums.iter_mut().enumerate() {
            *sum += shares[value(word, r.slot)];
        }
        (r.end, r.slot) = (r.end + self.way.slot, r.slot + 1);
        if !r.slot.is_multiple_of(PLACES) {
            self.receiving = Some(r);
            return None;
        }
        let best = (0..64).fold(0, |b, i| if r.sums[i] > r.sums[b] { i } else { b });
        let second = (0..64).filter(|i| *i != best).map(|i| r.sums[i]).fold(0.0, f32::max);
        let begun = r.words.len() >= HEAD;
        r.words.push((best as u8, r.sums[best] - second));
        r.sums = [0.0; 64];
        let unclear = r.words.iter().filter(|(_, ahead)| *ahead < AHEAD).count();
        // Noise alone looks like a mark now and then, but not like the first words. And a sender may stop in a frame
        if unclear > if begun { 2 * self.way.checks } else { 1 } {
            return begun.then_some(Heard::Damaged);
        }
        if let Some((letters, _)) = r.words.get(2) {
            let all = HEAD + *letters as usize + 2 + self.way.checks;
            if *letters as usize > MOST {
                return None;
            }
            if r.words.len() == all {
                self.earliest = now;
                let frame = Frame::of(&r.words, self.way.checks);
                return Some(frame.map_or(Heard::Damaged, Heard::Whole));
            }
        }
        let begins = r.words.len() == HEAD;
        self.receiving = Some(r);
        begins.then_some(Heard::Begin)
    }
}

/// The text that came, and which frame was the last.
#[derive(Default)]
pub struct Receiver {
    last: Option<Frame>,
}
impl Receiver {
    /// For each whole frame: its confirmation, and its letters if it is new. One that comes again was not heard to be confirmed.
    pub fn take(&mut self, frame: Frame) -> Option<(Frame, Option<Vec<u8>>)> {
        if frame.kind != TEXT {
            return None;
        }
        let answer = Frame {
            kind: CONFIRMATION,
            number: frame.number,
            letters: Vec::new(),
        };
        let new = self.last.as_ref() != Some(&frame);
        let letters = new.then(|| frame.letters.iter().map(|l| LETTERS[*l as usize & 63]).collect());
        self.last = Some(frame);
        Some((answer, letters))
    }
}
