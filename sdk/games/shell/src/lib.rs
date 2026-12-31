//! The games' way to the camera: the picture of palette indices goes to the screen, the keys become [`Held`], the time
//! becomes steps of the simulation.
#![cfg_attr(target_os = "none", no_std)]
extern crate alloc;

mod sound;

use alloc::boxed::Box;
use games_kit::synth::Change;
use games_kit::{HEIGHT, Held, Picture, STEPS, WIDTH};
use h92::keys::{Event, Key, KeySet, Keys};
use h92::screen::Frame;
use h92::{H92, Instant, Micros, println};

/// Microseconds in a step.
const STEP: u32 = 1_000_000 / STEPS as u32;
/// After a longer picture than this many steps the game is slower than the time.
const MOST_STEPS: u32 = 8;
/// How often the pictures per second go to the serial port.
const REPORT: Micros = Micros::from_secs(5);

/// The colours of a palette, as the screen wants them.
pub struct Palette([u32; 256]);
impl Palette {
    /// `colour` gives red, green and blue, 0 to 255, for an index.
    pub fn new(colour: impl Fn(u8) -> (u8, u8, u8)) -> Palette {
        Palette(core::array::from_fn(|i| {
            let (r, g, b) = colour(i as u8);
            // To the nearest of the 32 or 64 levels, or greys get a tint
            let level = |v: u8, most: u32| (v as u32 * most + 127) / 255;
            level(r, 31) << 11 | level(g, 63) << 5 | level(b, 31)
        }))
    }
}

/// Puts a picture of palette indices into the framebuffer, turned.
pub fn turn(from: &Picture, palette: &Palette, to: &mut Frame) {
    // Four columns at a time, from the bottom up: a word read is four indices, a word written two pixels
    let from = from.0.as_ptr().cast::<u32>();
    let to = to.0.as_mut_ptr().cast::<u32>();
    const ROW: usize = WIDTH / 4;
    const COLUMN: usize = HEIGHT / 2;
    for four in 0..ROW {
        // SAFETY: the rows go from HEIGHT - 1 down to 0 and four < ROW, so all reads are in `from`, whose type is aligned
        // to 16 bytes. The writes are the COLUMN words of columns 4 * four to 4 * four + 3; the frame has WIDTH columns and
        // is aligned to 16 bytes.
        unsafe {
            let bottom = from.add((HEIGHT - 1) * ROW + four);
            let columns = to.add(4 * four * COLUMN);
            for pair in 0..COLUMN {
                let low = bottom.sub(2 * pair * ROW);
                let (a, b) = (*low, *low.sub(ROW));
                let word = |shift: u32| {
                    let colour = |w: u32| palette.0[(w >> shift & 0xff) as usize];
                    colour(a) | colour(b) << 16
                };
                let out = columns.add(pair);
                *out = word(0);
                *out.add(COLUMN) = word(8);
                *out.add(2 * COLUMN) = word(16);
                *out.add(3 * COLUMN) = word(24);
            }
        }
    }
}

/// The keys that are down now, or were for a moment since the last call.
pub fn held(keys: &mut Keys) -> Held {
    let mut tapped = KeySet::default();
    while let Some(event) = keys.poll_settled() {
        if let Event::Pressed(key) = event {
            tapped = tapped | key.into();
        }
    }
    let bit = |key| match key {
        Key::Projector => Held::UP,
        Key::Left => Held::DOWN,
        Key::Shutter => Held::LEFT,
        Key::Right => Held::RIGHT,
        Key::Ok => Held::OK,
        Key::Power => Held::POWER,
    };
    Held((keys.all_held() | tapped).iter().map(bit).sum())
}

/// From the time to steps of the simulation.
pub struct Steps {
    last: Instant,
    owed: u32,
}
impl Steps {
    pub fn new() -> Steps {
        Steps {
            last: Instant::now(),
            owed: 0,
        }
    }
    /// The steps to do before the next picture.
    pub fn due(&mut self) -> u32 {
        let now = Instant::now();
        self.owed = (self.owed + (now - self.last).0 as u32).min(MOST_STEPS * STEP);
        self.last = now;
        let n = self.owed / STEP;
        self.owed -= n * STEP;
        n
    }
}
impl Default for Steps {
    fn default() -> Steps {
        Steps::new()
    }
}

/// For a game that needs a part of [`H92`] for itself, there are [`held`], [`Steps`] and [`turn`].
pub struct Shell {
    pub h: H92,
    /// The game draws here
    pub picture: Box<Picture>,
    player: sound::Player,
    steps: Steps,
    report: Report,
}

struct Report {
    since: Instant,
    pictures: u32,
    work: u64,
}

impl Shell {
    pub fn new(h: H92) -> Shell {
        // SAFETY: zeros are a picture. In place on the heap: it is too large for the stack
        let picture = unsafe { Box::<Picture>::new_zeroed().assume_init() };
        let now = Instant::now();
        Shell {
            h,
            picture,
            player: sound::Player::default(),
            steps: Steps::new(),
            report: Report {
                since: now,
                pictures: 0,
                work: 0,
            },
        }
    }
    /// See [`held`].
    pub fn keys(&mut self) -> Held {
        held(&mut self.h.keys)
    }
    /// See [`Steps::due`].
    pub fn steps(&mut self) -> u32 {
        self.steps.due()
    }
    /// Plays, on a voice below [`games_kit::synth::VOICES`].
    pub fn sound(&mut self, voice: usize, change: Change) {
        self.player.change(&mut self.h.sound, voice, change);
    }
    /// Shows the picture.
    pub fn show(&mut self, palette: &Palette) {
        turn(&self.picture, palette, self.h.screen.frame());
        let r = &mut self.report;
        r.work += self.steps.last.elapsed().0;
        r.pictures += 1;
        if let Err(e) = self.h.screen.swap() {
            println!("picture lost: {e:?}");
        }
        let time = r.since.elapsed();
        if time > REPORT {
            let n = r.pictures as u64;
            println!(
                "{} pictures in {} ms, {} us of work each",
                n,
                time.as_millis(),
                r.work / n
            );
            (r.since, r.pictures, r.work) = (Instant::now(), 0, 0);
        }
    }
}
