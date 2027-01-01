//! The games' way to the camera: the picture of palette indices goes to the screen, the buttons become [`Held`], the
//! time becomes steps of the simulation.
#![cfg_attr(target_os = "none", no_std)]
extern crate alloc;

mod sound;

use alloc::boxed::Box;
use games_kit::synth::Change;
use games_kit::{HEIGHT, Held, Picture, STEPS, WIDTH};
use h92::buttons::{Button, ButtonSet, Event};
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
fn turn(from: &Picture, palette: &Palette, to: &mut Frame) {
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

pub struct Shell {
    pub h: H92,
    /// The game draws here
    pub picture: Box<Picture>,
    player: sound::Player,
    held: Held,
    last: Instant,
    owed: u32,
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
            held: Held(0),
            last: now,
            owed: 0,
            report: Report {
                since: now,
                pictures: 0,
                work: 0,
            },
        }
    }
    /// The buttons that are down now, or were for a moment since the last call.
    pub fn buttons(&mut self) -> Held {
        let mut tapped = ButtonSet::default();
        while let Some(event) = self.h.buttons.poll_settled() {
            if let Event::Pressed(button) = event {
                tapped = tapped | button.into();
            }
        }
        let bit = |button| match button {
            Button::Projector => Held::UP,
            Button::Left => Held::DOWN,
            Button::Shutter => Held::LEFT,
            Button::Right => Held::RIGHT,
            Button::Ok => Held::OK,
            Button::Power => Held::POWER,
        };
        self.held = Held((self.h.buttons.all_held() | tapped).iter().map(bit).sum());
        self.held
    }
    /// The steps to do before the next picture.
    pub fn steps(&mut self) -> u32 {
        let now = Instant::now();
        self.owed = (self.owed + (now - self.last).0 as u32).min(MOST_STEPS * STEP);
        self.last = now;
        let n = self.owed / STEP;
        self.owed -= n * STEP;
        n
    }
    /// Plays, on a voice below [`games_kit::synth::VOICES`].
    pub fn sound(&mut self, voice: usize, change: Change) {
        self.player.change(&mut self.h.sound, voice, change);
    }
    /// Shows the picture.
    pub fn show(&mut self, palette: &Palette) {
        turn(&self.picture, palette, self.h.screen.frame());
        let r = &mut self.report;
        r.work += self.last.elapsed().0;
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
