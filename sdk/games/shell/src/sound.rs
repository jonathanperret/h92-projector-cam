//! What the games ask of a synthesiser of a few voices. [`Silent`] until the SDK has one.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wave {
    Square,
    /// A square that is up a quarter of the time
    Pulse,
    Triangle,
    Saw,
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

pub trait Sound {
    /// `voice` is below [`VOICES`].
    fn change(&mut self, voice: usize, change: Change);
}

/// No sound.
pub struct Silent;
impl Sound for Silent {
    fn change(&mut self, _: usize, _: Change) {}
}
