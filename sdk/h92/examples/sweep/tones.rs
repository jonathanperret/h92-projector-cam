//! What the app `sweep` plays and understands. Without the camera, so that the tests can run it on the computer.
use alloc::vec::Vec;

/// Samples a second of the output, and about as many of the microphone
pub const RATE: u32 = 48_000;
/// The largest amplitude, whatever the computer asks for: -30 dB of full scale
pub const CEILING: u32 = 1036;
/// Nothing lower, which more people would hear, and nothing that the output cannot make
pub const LOWEST: u32 = 15_000;
pub const HIGHEST: u32 = 22_000;
pub const LONGEST_MS: u32 = 1000;
const FADE: usize = 30 * RATE as usize / 1000;
/// The most samples of a recording: 10 s, 960 KB
pub const MOST: usize = 480_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// `t HZ AMPLITUDE MS`
    Tone { hz: u32, amplitude: u32, ms: u32 },
    /// `r SAMPLES`
    Record(usize),
    /// `q`
    Quiet,
}
impl Command {
    /// `None` for anything out of range, but for the amplitude, which is lowered to [`CEILING`].
    pub fn of(line: &[u8]) -> Option<Command> {
        let mut words = core::str::from_utf8(line).ok()?.split_ascii_whitespace();
        let name = words.next()?;
        let mut number = || words.next()?.parse::<u32>().ok();
        let command = match name {
            "t" => {
                let (hz, amplitude, ms) = (number()?, number()?.min(CEILING), number()?);
                let good = (LOWEST..=HIGHEST).contains(&hz) && (100..=LONGEST_MS).contains(&ms);
                good.then_some(Command::Tone { hz, amplitude, ms })?
            }
            "r" => Command::Record(number().map(|n| n as usize).filter(|n| (1..=MOST).contains(n))?),
            "q" => Command::Quiet,
            _ => return None,
        };
        words.next().is_none().then_some(command)
    }
}

/// CRC-32 of the samples as the computer reads them, low byte first: requests to the camera have arrived damaged, so the
/// answers are checked too.
pub fn crc32(samples: &[i16]) -> u32 {
    const TABLE: [u32; 256] = {
        let (mut table, mut n) = ([0; 256], 0);
        while n < 256 {
            let (mut c, mut bit) = (n as u32, 0);
            while bit < 8 {
                c = if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 };
                bit += 1;
            }
            table[n] = c;
            n += 1;
        }
        table
    };
    let bytes = samples.iter().flat_map(|s| s.to_le_bytes());
    !bytes.fold(!0, |c, b| c >> 8 ^ TABLE[(c as u8 ^ b) as usize])
}

/// Puts lines together from what comes.
#[derive(Default)]
pub struct Lines(Vec<u8>);
impl Lines {
    /// The line that this byte ends.
    pub fn add(&mut self, byte: u8) -> Option<Vec<u8>> {
        if byte == b'\n' {
            return Some(core::mem::take(&mut self.0));
        }
        // One that is too long is no command: its start is lost
        if self.0.len() == 64 {
            self.0.clear();
        }
        self.0.push(byte);
        None
    }
}

/// The sine of `phase`, of which 2^32 are a whole turn, with 30 bits of fraction; right to 0.0002.
fn sine(phase: u32) -> i64 {
    const ONE: i64 = 1 << 30;
    let x = phase as i32 as i64;
    // In quarter turns, from -1 to 1
    let x = if x.abs() > ONE { x.signum() * 2 * ONE - x } else { x };
    let times = |a: i64, b: i64| (a * b) >> 30;
    let square = times(x, x);
    let mut sum = -5_026_948;
    for term in [85_569_286, -693_598_668, 1_686_629_713] {
        sum = term + times(square, sum);
    }
    times(x, sum)
}

/// A sine with raised-cosine fades of 30 ms, which begins and ends at 0.
pub fn tone(hz: u32, amplitude: u32, ms: u32) -> Vec<i16> {
    let amplitude = amplitude.min(CEILING) as i64;
    let count = (RATE / 1000 * ms.min(LONGEST_MS)) as usize;
    let step = (((hz as u64) << 32) / RATE as u64) as u32;
    let sample = |i: usize| {
        let from_end = i.min(count - 1 - i).min(FADE);
        // The square of a sine is a raised cosine
        let fade = sine(((from_end as u64) << 30).div_euclid(FADE as u64) as u32) >> 15;
        let gain = (fade * fade) >> 15;
        let s = sine(step.wrapping_mul(i as u32)) * amplitude * gain;
        ((s + (1 << 44)) >> 45) as i16
    };
    (0..count).map(sample).collect()
}
