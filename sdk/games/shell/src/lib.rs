//! The games' way to the camera: the picture of palette indices goes to the screen, the keys become [`Held`], the time
//! becomes steps of the simulation.
#![cfg_attr(target_os = "none", no_std)]
extern crate alloc;

pub mod sound;

use alloc::boxed::Box;
use games_kit::{HEIGHT, Held, Picture, Pixels, STEPS, WIDTH};
use h92::keys::Key;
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

/// Puts a picture of palette indices into the frame buffer, turned.
fn turn(from: &Pixels, palette: &Palette, to: &mut Frame) {
    // A column at a time, from the bottom up, two pixels a word. Neighbouring columns share the lines of the cache.
    let to = to.0.as_mut_ptr().cast::<u32>();
    for x in 0..WIDTH {
        // SAFETY: x < WIDTH and the rows go from HEIGHT - 1 down to 0, so all reads are in `from`. The writes are the
        // HEIGHT / 2 words of column x; the frame has WIDTH columns and is aligned to 16 bytes.
        unsafe {
            let bottom = from.as_ptr().add((HEIGHT - 1) * WIDTH + x);
            let column = to.add(x * HEIGHT / 2);
            for pair in 0..HEIGHT / 2 {
                let low = bottom.sub(2 * pair * WIDTH);
                let (a, b) = (*low, *low.sub(WIDTH));
                *column.add(pair) = palette.0[a as usize] | palette.0[b as usize] << 16;
            }
        }
    }
}

pub struct Shell {
    pub h: H92,
    /// The game draws here
    pub picture: Box<Picture>,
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
    /// The key that is down now.
    pub fn keys(&mut self) -> Held {
        while self.h.keys.poll_settled().is_some() {}
        self.held = Held(match self.h.keys.held() {
            None => 0,
            Some(Key::Projector) => Held::UP,
            Some(Key::Shutter) => Held::DOWN,
            Some(Key::Left) => Held::LEFT,
            Some(Key::Right) => Held::RIGHT,
            Some(Key::Ok) => Held::OK,
            Some(Key::Power) => Held::POWER,
        });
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
    /// Shows the picture.
    pub fn show(&mut self, palette: &Palette) {
        turn(&self.picture.0, palette, self.h.screen.frame());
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
