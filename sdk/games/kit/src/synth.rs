//! A synthesiser of a few voices, as old games had them: five waves, sliding pitches, melodies. Integers only.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wave {
    Square,
    /// A square that is up a quarter of the time
    Pulse,
    Triangle,
    Saw,
    /// A new random value at each turn of the wave
    Noise,
}

/// A sound that fades out by itself, its pitch sliding from one value to another.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tone {
    pub wave: Wave,
    pub hz: u16,
    pub to_hz: u16,
    pub ms: u16,
    /// 0 to 255
    pub volume: u8,
}

/// A note of a melody; 0 Hz is a rest.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Note {
    pub hz: u16,
    pub ms: u16,
}
pub const fn note(hz: u16, ms: u16) -> Note {
    Note { hz, ms }
}

/// What can happen to a voice. A new sound takes the place of the one it plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Change {
    Play(Tone),
    Melody(&'static [Note], Wave, u8),
    /// Sounds until released: pitch and volume. A voice that sounds already goes on without a click
    Hold(Wave, u16, u8),
    /// Slides the pitch of a held sound, in milliseconds
    Glide(u16, u16),
    /// Fades out, in milliseconds
    Release(u16),
}

pub const VOICES: usize = 4;

/// Samples between two changes of pitch and volume.
const GROUP: usize = 16;
/// Groups a sound takes to come or go where it is not told how long: shorter clicks.
const SOFT: u32 = 6;
/// Volumes have 16 bits of fraction, pitches are in 1/2^28 of a turn a sample.
const VOLUME: u32 = 16;
const TURN: u32 = 28;

/// A value on its way to another.
#[derive(Clone, Copy)]
struct Ramp {
    now: i32,
    to: i32,
    by: i32,
}
impl Ramp {
    const ZERO: Ramp = Ramp { now: 0, to: 0, by: 0 };
    /// Goes to a value in so many groups.
    fn go(&mut self, to: i32, groups: u32) {
        self.to = to;
        let way = to - self.now;
        self.by = way / groups.max(1) as i32;
        if self.by == 0 {
            self.by = way.signum();
        }
    }
    fn jump(&mut self, to: i32) {
        *self = Ramp { now: to, to, by: 0 };
    }
    fn step(&mut self) {
        let next = self.now + self.by;
        self.now = if self.by >= 0 {
            next.min(self.to)
        } else {
            next.max(self.to)
        };
    }
}

#[derive(Clone, Copy)]
struct Melody {
    rest: &'static [Note],
    volume: i32,
    /// Groups left of the note
    left: u32,
}

#[derive(Clone, Copy)]
struct Voice {
    wave: Wave,
    phase: u32,
    pitch: Ramp,
    volume: Ramp,
    melody: Option<Melody>,
    random: u32,
}

impl Voice {
    const SILENT: Voice = Voice {
        wave: Wave::Square,
        phase: 0,
        pitch: Ramp::ZERO,
        volume: Ramp::ZERO,
        melody: None,
        random: 0x2545_f491,
    };
    fn sounds(&self) -> bool {
        self.volume.now != 0 || self.volume.to != 0 || self.melody.is_some()
    }
    /// One group further in the melody.
    fn sing(&mut self, rate: u32) {
        let Some(m) = &mut self.melody else { return };
        if m.left == 0 {
            let Some((note, rest)) = m.rest.split_first() else {
                self.melody = None;
                return;
            };
            (m.rest, m.left) = (rest, groups(note.ms, rate).max(1));
            if note.hz != 0 {
                self.pitch.jump(pitch(note.hz, rate));
                self.volume.go(m.volume, SOFT / 2);
            }
        }
        m.left -= 1;
        if m.left == SOFT {
            self.volume.go(0, SOFT);
        }
    }
    fn add(&mut self, sum: &mut [i32], rate: u32) {
        for group in sum.chunks_mut(GROUP) {
            self.sing(rate);
            self.volume.step();
            self.pitch.step();
            let (volume, step) = (self.volume.now >> VOLUME, (self.pitch.now as u32) << (32 - TURN));
            if volume == 0 {
                continue;
            }
            // A sample is within 32768, a volume below 256: 8 bits less, and as each voice may be there at once, 2 more
            let mut wave = |shape: fn(u32) -> i32| {
                for s in group.iter_mut() {
                    *s += (shape(self.phase) * volume) >> 10;
                    self.phase = self.phase.wrapping_add(step);
                }
            };
            match self.wave {
                // Squares have more energy than the others
                Wave::Square => wave(|p| if p >> 31 == 0 { 20_000 } else { -20_000 }),
                Wave::Pulse => wave(|p| if p >> 30 == 0 { 30_000 } else { -10_000 }),
                Wave::Saw => wave(|p| (p >> 16) as i32 - 32_768),
                Wave::Triangle => wave(|p| {
                    let up = (p >> 15) as i32;
                    (if up < 0x1_0000 { up } else { 0x1_ffff - up }) - 32_768
                }),
                Wave::Noise => {
                    for s in group.iter_mut() {
                        *s += ((self.random as i16 as i32) * volume) >> 10;
                        let (phase, turned) = self.phase.overflowing_add(step);
                        self.phase = phase;
                        if turned {
                            self.random ^= self.random << 13;
                            self.random ^= self.random >> 17;
                            self.random ^= self.random << 5;
                        }
                    }
                }
            }
        }
    }
}

fn groups(ms: u16, rate: u32) -> u32 {
    ms as u32 * (rate / GROUP as u32) / 1000
}
fn pitch(hz: u16, rate: u32) -> i32 {
    // Not above half the samples: that would be another, lower sound
    (((hz as u32).min(rate / 2) as u64) << TURN).div_euclid(rate as u64) as i32
}

/// The voices together, for an output of `rate` samples a second.
pub struct Synth {
    voices: [Voice; VOICES],
    rate: u32,
}

impl Synth {
    pub const fn new(rate: u32) -> Synth {
        Synth {
            voices: [Voice::SILENT; VOICES],
            rate,
        }
    }
    /// `voice` is below [`VOICES`].
    pub fn change(&mut self, voice: usize, change: Change) {
        let rate = self.rate;
        let v = &mut self.voices[voice];
        match change {
            Change::Play(t) => {
                (v.wave, v.melody) = (t.wave, None);
                v.pitch.jump(pitch(t.hz, rate));
                v.pitch.go(pitch(t.to_hz, rate), groups(t.ms, rate));
                v.volume.jump((t.volume as i32) << VOLUME);
                v.volume.go(0, groups(t.ms, rate));
            }
            Change::Melody(notes, wave, volume) => {
                v.wave = wave;
                v.volume.go(0, 1);
                v.melody = Some(Melody {
                    rest: notes,
                    volume: (volume as i32) << VOLUME,
                    left: 0,
                });
            }
            Change::Hold(wave, hz, volume) => {
                (v.wave, v.melody) = (wave, None);
                v.pitch.jump(pitch(hz, rate));
                v.volume.go((volume as i32) << VOLUME, SOFT);
            }
            Change::Glide(hz, ms) => v.pitch.go(pitch(hz, rate), groups(ms, rate)),
            Change::Release(ms) => {
                v.melody = None;
                v.volume.go(0, groups(ms, rate));
            }
        }
    }
    /// Whether any voice sounds.
    pub fn sounds(&self) -> bool {
        self.voices.iter().any(Voice::sounds)
    }
    /// Makes the next samples.
    pub fn fill(&mut self, out: &mut [i16]) {
        for out in out.chunks_mut(8 * GROUP) {
            let mut sum = [0i32; 8 * GROUP];
            let sum = &mut sum[..out.len()];
            for v in self.voices.iter_mut().filter(|v| v.sounds()) {
                v.add(sum, self.rate);
            }
            for (o, s) in out.iter_mut().zip(sum) {
                *o = (*s).clamp(-32_768, 32_767) as i16;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RATE: u32 = 16_000;

    fn samples(s: &mut Synth, ms: usize) -> Vec<i16> {
        let mut out = vec![0; ms * 16];
        // In the blocks of the output
        out.chunks_mut(160).for_each(|b| s.fill(b));
        out
    }
    fn loudest(s: &[i16]) -> i32 {
        s.iter().map(|&s| (s as i32).abs()).max().unwrap()
    }
    fn hz(s: &[i16]) -> f64 {
        let ups = s.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
        ups as f64 * RATE as f64 / s.len() as f64
    }

    #[test]
    fn a_tone_has_its_pitch_and_ends() {
        for wave in [Wave::Square, Wave::Pulse, Wave::Triangle, Wave::Saw] {
            let mut s = Synth::new(RATE);
            let (hz_, ms, volume) = (440, 500, 200);
            s.change(
                1,
                Change::Play(Tone {
                    wave,
                    hz: hz_,
                    to_hz: hz_,
                    ms,
                    volume,
                }),
            );
            let all = samples(&mut s, 510);
            assert!((hz(&all[..4000]) - 440.0).abs() < 8.0, "{wave:?}: {}", hz(&all[..4000]));
            assert!(loudest(&all[..800]) > 3 * loudest(&all[6400..7200]) && !s.sounds());
        }
    }
    #[test]
    fn a_held_sound_glides_without_a_gap() {
        let mut s = Synth::new(RATE);
        s.change(0, Change::Hold(Wave::Saw, 200, 100));
        assert!((hz(&samples(&mut s, 500)) - 200.0).abs() < 6.0);
        s.change(0, Change::Glide(400, 100));
        samples(&mut s, 100);
        assert!((hz(&samples(&mut s, 500)) - 400.0).abs() < 6.0);
        s.change(0, Change::Release(50));
        assert!(s.sounds());
        samples(&mut s, 60);
        assert!(!s.sounds());
    }
    #[test]
    fn a_melody_takes_its_time() {
        static NOTES: [Note; 3] = [note(500, 200), note(0, 100), note(1000, 200)];
        let mut s = Synth::new(RATE);
        s.change(3, Change::Melody(&NOTES, Wave::Square, 100));
        let all = samples(&mut s, 520);
        assert!((hz(&all[320..2880]) - 500.0).abs() < 12.0);
        assert_eq!(loudest(&all[3300..4700]), 0);
        assert!((hz(&all[5120..7680]) - 1000.0).abs() < 12.0);
        assert!(!s.sounds());
    }
    #[test]
    fn all_voices_at_their_loudest_fit() {
        let mut s = Synth::new(RATE);
        for (v, wave) in [Wave::Noise, Wave::Saw, Wave::Triangle, Wave::Pulse]
            .into_iter()
            .enumerate()
        {
            s.change(v, Change::Hold(wave, 60_000, 255));
            s.change(v, Change::Glide(300 + v as u16, 0));
        }
        let all = samples(&mut s, 1000);
        assert!(loudest(&all) > 15_000 && loudest(&all) < 32_700);
    }
}
