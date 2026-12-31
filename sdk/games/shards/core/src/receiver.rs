//! The receiver of a remote control that works by near-ultrasonic sound.
//!
//! The remote sends one tone for as long as it is there, the pilot at 18000 Hz, and one for each button that is held,
//! 18375 Hz and 375 Hz more for each next one. It makes them all quieter when it adds one.
//!
//! - A bandpass filter leaves 1 sample in 8. What it folds onto the tones is far from them, and 30 dB down or more.
//! - Every 256 samples (5.3 ms), 512 samples under a Hann window give the powers at the nine tones, and at the ten places
//!   halfway between them and beside them, where only noise is.
//! - A tone counts when it is 12 dB above the average noise beside it, and no more than 21 dB below the strongest tone:
//!   the distortion of a loudspeaker puts weak tones on the others' places. Two such checks in a row are a press.
//! - A press ends after two checks in a row 12 dB below its own level so far, which an echo soon is, or less than 6 dB
//!   above the noise. The remote may so go from one button to seven at once, when each tone is 12 dB quieter.
//! - The lower half of the ten places tells how loud the noise is now. A sudden sound raises them all: nothing changes
//!   until it is over, or until the average has followed it.
//!
//! Integers only, no hardware. `add` never waits.
use games_kit::fixed::{cos, sin};

pub const BUTTONS: usize = 8;
/// With the pilot, the first
const TONES: usize = BUTTONS + 1;
const PLACES: usize = TONES + 1;
/// Places and tones in turn, by their frequency
const LINES: usize = TONES + PLACES;
/// Of the first place, and from one line to the next, in tenths of a hertz
const FIRST: u64 = 178_125;
const STEP: u64 = 1875;
/// The middle of the band
const MIDDLE: u64 = 195_000;

/// Samples in the filter, and from one of its results to the next
const TAPS: usize = 24;
const EVERY: usize = 8;
/// Results of the filter in a window, and from one window to the next
const WINDOW: usize = 64;
const HOP: usize = WINDOW / 2;

/// Checks before the first decision, for the average noise
const SETTLE: u32 = 16;
/// Checks in a row for a change of a button
const SURE: u32 = 2;
/// The same for the pilot, to be there (43 ms) and to be gone (200 ms)
const PILOT_THERE: u32 = 8;
const PILOT_GONE: u32 = 37;
/// The least average noise: below the rounding of the samples
const LEAST: u64 = 1000;
/// Sudden noise is so many 16ths of the average and more
const SUDDEN: u64 = 4 * 16;

/// A button has changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Change {
    pub button: u8,
    pub pressed: bool,
}

#[derive(Clone, Copy, Default)]
struct Tone {
    on: bool,
    /// Checks in a row that say otherwise
    against: u32,
    /// The power while it is on
    level: u64,
    /// What may be left of it in the room after its end
    echo: u64,
}

pub struct Receiver {
    filter: [(i16, i16); TAPS],
    samples: [i16; TAPS],
    kept: usize,
    window: [(i32, i32); WINDOW],
    filled: usize,
    /// For each line, from the middle of the window to its end
    factors: [[(i16, i16); HOP]; LINES],
    tones: [Tone; TONES],
    /// Averages: at each place, and of the sum of the lower half
    noise: [u64; PLACES],
    low: u64,
    checks: u32,
}

/// The part of a turn that `tenths` of a hertz make in `n` samples, 65536 being a whole one.
fn angle(tenths: u64, n: usize, millihertz: u64) -> i32 {
    // Without the whole turns, before anything is lost to rounding
    let turn = tenths * 100 * n as u64 % millihertz;
    ((turn << 16) / millihertz) as i32
}
/// A Hann window of `n`, with 14 bits of fraction.
fn hann(i: usize, n: usize) -> i32 {
    8192 - cos(((2 * i + 1) << 15) as i32 / n as i32) / 2
}

impl Receiver {
    /// For so many thousandths of a sample a second: the rate that the microphone really has.
    pub fn new(millihertz: u64) -> Receiver {
        // `weight` at 1 is 1 << 14; the result at 1 is 1024
        let factor = |tenths, n, weight: i32| {
            let a = angle(tenths, n, millihertz);
            let part = |v: i32| ((v * (weight >> 2)) >> 16) as i16;
            (part(cos(a)), part(-sin(a)))
        };
        Receiver {
            filter: core::array::from_fn(|i| factor(MIDDLE, i, hann(i, TAPS))),
            samples: [0; TAPS],
            kept: 0,
            window: [(0, 0); WINDOW],
            filled: 0,
            factors: core::array::from_fn(|line| {
                let tenths = FIRST + STEP * line as u64;
                core::array::from_fn(|i| factor(tenths, EVERY / 2 * (2 * i + 1), hann(HOP + i, WINDOW)))
            }),
            tones: [Tone::default(); TONES],
            noise: [0; PLACES],
            low: 0,
            checks: 0,
        }
    }

    /// Takes the next samples. `tell` gets each change of a button, at once.
    pub fn add(&mut self, samples: &[i16], mut tell: impl FnMut(Change)) {
        let mut rest = samples;
        while !rest.is_empty() {
            let (new, after) = rest.split_at(rest.len().min(TAPS - self.kept));
            self.samples[self.kept..][..new.len()].copy_from_slice(new);
            self.kept += new.len();
            rest = after;
            if self.kept < TAPS {
                return;
            }
            let (mut re, mut im) = (0, 0);
            for (s, (c, d)) in self.samples.iter().zip(&self.filter) {
                re += *s as i32 * *c as i32;
                im += *s as i32 * *d as i32;
            }
            self.samples.copy_within(EVERY.., 0);
            self.kept -= EVERY;
            self.window[self.filled] = (re >> 12, im >> 12);
            self.filled += 1;
            if self.filled == WINDOW {
                self.check(&mut tell);
                self.window.copy_within(HOP.., 0);
                self.filled = HOP;
            }
        }
    }

    /// Whether the remote is there. Without it no button is held.
    pub fn is_there(&self) -> bool {
        self.tones[0].on
    }
    /// The buttons that are held, one bit each.
    pub fn held(&self) -> u8 {
        let buttons = self.tones[1..].iter().enumerate();
        buttons.map(|(i, t)| (t.on as u8) << i).sum()
    }
    /// The pilot's level above the noise beside it, in decibels; 0 without a pilot.
    pub fn pilot_db(&self) -> u32 {
        if !self.is_there() {
            return 0;
        }
        let ratio = (self.tones[0].level << 8) / self.beside(0);
        let whole = ratio.max(256).ilog2();
        // The logarithm to base 2 with 8 bits of fraction, by straight lines
        let log = ((whole - 8) << 8) + ((ratio.max(256) << 8 >> whole) as u32 - 256);
        log * 3010 / 256_000
    }

    /// The sum and the difference of two results of the filter as far after the middle of the window as before it. Their
    /// factors differ only in a sign, so the pair needs half the multiplications.
    fn pairs(&self) -> [[i32; 4]; HOP] {
        core::array::from_fn(|i| {
            let (a, b) = (self.window[HOP + i], self.window[HOP - 1 - i]);
            [a.0 + b.0, a.1 + b.1, a.0 - b.0, a.1 - b.1]
        })
    }
    /// Of a line, from [`Receiver::pairs`].
    fn power(&self, line: usize, pairs: &[[i32; 4]; HOP]) -> u64 {
        let (mut re, mut im) = (0i32, 0i32);
        for ([a, b, x, y], (c, d)) in pairs.iter().zip(&self.factors[line]) {
            let (c, d) = (*c as i32, *d as i32);
            re = re.wrapping_add(a * c).wrapping_sub(y * d);
            im = im.wrapping_add(b * c).wrapping_add(x * d);
        }
        let square = |v: i32| (v >> 8) as i64 * (v >> 8) as i64;
        (square(re) + square(im)) as u64
    }
    /// The average noise beside a tone. The lower side: another tone may reach the other one, if a clock is off.
    fn beside(&self, tone: usize) -> u64 {
        self.noise[tone].min(self.noise[tone + 1]).max(LEAST)
    }

    fn check(&mut self, tell: &mut impl FnMut(Change)) {
        let pairs = self.pairs();
        let powers: [u64; LINES] = core::array::from_fn(|line| self.power(line, &pairs));
        let places: [u64; PLACES] = core::array::from_fn(|i| powers[2 * i]);
        let powers: [u64; TONES] = core::array::from_fn(|i| powers[2 * i + 1]);
        let mut sorted = places;
        sorted.sort_unstable();
        let low: u64 = sorted[..PLACES / 2].iter().sum();
        self.checks += 1;
        if self.checks <= SETTLE {
            for (noise, new) in self.noise.iter_mut().zip(places) {
                *noise += new / SETTLE as u64;
            }
            self.low += low / SETTLE as u64;
            return;
        }
        // 33 dB below the strongest tone may be its own: distortion, or its start and end, which are never sudden noise
        let own = powers.iter().copied().max().unwrap_or(0) / 2048;
        // How far the noise is above its average now, in 16ths
        let now = (low * 16 / self.low.max(LEAST).max(2 * own)).max(16);
        let sudden = now >= SUDDEN;

        for (i, p) in powers.into_iter().enumerate() {
            let noise = self.beside(i).max(own) * now / 16;
            let pilot = self.tones[0].on;
            let t = &mut self.tones[i];
            t.echo -= t.echo / 16;
            let clear = match (i, t.on) {
                (0, false) => p > 16 * noise && !sudden,
                (0, true) => p > 4 * noise,
                _ if sudden => continue,
                (_, false) => pilot && p > 16 * noise && 8 * p > t.echo,
                (_, true) => p > 4 * noise && 16 * p > t.level,
            };
            if t.on && clear {
                // It rises soon and falls slowly, or it would follow the echo at the end
                let part = if p > t.level { 4 } else { 64 };
                t.level = t.level - t.level / part + p / part;
            }
            if clear == t.on {
                t.against = 0;
                continue;
            }
            t.against += 1;
            let enough = match (i, t.on) {
                (0, false) => PILOT_THERE,
                (0, true) => PILOT_GONE,
                _ => SURE,
            };
            if t.against < enough {
                continue;
            }
            let pressed = !t.on;
            *t = Tone {
                on: pressed,
                against: 0,
                level: p,
                echo: if pressed { 0 } else { t.level },
            };
            if let Some(button) = i.checked_sub(1) {
                tell(Change {
                    button: button as u8,
                    pressed,
                });
            } else if !pressed {
                for (button, t) in self.tones[1..].iter_mut().enumerate() {
                    if core::mem::take(t).on {
                        tell(Change {
                            button: button as u8,
                            pressed: false,
                        });
                    }
                }
            }
        }
        // It rises by a fifth in a check at most: a click hardly moves it
        let follow = |average: &mut u64, new: u64| {
            let old = (*average).max(LEAST);
            *average = old - old / 16 + new.min(4 * old) / 16;
        };
        self.noise.iter_mut().zip(places).for_each(|(n, new)| follow(n, new));
        follow(&mut self.low, low);
    }
}
