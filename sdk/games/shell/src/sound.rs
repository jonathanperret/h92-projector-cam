//! The games' synthesiser on the camera's loudspeaker.
use core::cell::RefCell;
use critical_section::Mutex;
use games_kit::synth::{Change, Synth};
use h92::sound::{Sound, Voice};

/// Samples a second, the usual of `h.sound`.
const RATE: u32 = 16_000;

/// Changed by the game, played in the interrupt of the sound.
static SYNTH: Mutex<RefCell<Synth>> = Mutex::new(RefCell::new(Synth::new(RATE)));

fn with<R>(f: impl FnOnce(&mut Synth) -> R) -> R {
    critical_section::with(|cs| f(&mut SYNTH.borrow_ref_mut(cs)))
}

/// Plays the voices as long as one sounds. The output rests in between, and is left alone before the first sound.
#[derive(Default)]
pub struct Player(Option<Voice>);

impl Player {
    /// See [`Synth::change`].
    pub fn change(&mut self, out: &mut Sound, voice: usize, change: Change) {
        with(|s| s.change(voice, change));
        // After the change: the stream ends itself, in an interrupt, only when no voice sounds
        if !self.0.is_some_and(Voice::is_playing) && with(|s| s.sounds()) {
            out.set_output_rate(RATE);
            self.0 = Some(out.stream(|block| {
                with(|s| {
                    s.fill(block);
                    s.sounds()
                })
            }));
        }
    }
}
