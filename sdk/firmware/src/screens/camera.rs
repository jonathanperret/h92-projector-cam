//! Camera: the live picture, and photos on the card.
use super::*;
use crate::art;
use crate::board::FileError;
use crate::draw::{Area, PictureSize, H, W};
use crate::photo::{self, Effect, ZOOMS};
use alloc::format;
use alloc::vec::Vec;
use h92::keys::Key;

/// What the camera's key does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    One,
    /// After so many seconds
    Timer(u8),
    /// So many, one right after the other
    Burst(u8),
}
const MODES: [Mode; 6] = [
    Mode::One,
    Mode::Timer(3),
    Mode::Timer(5),
    Mode::Timer(10),
    Mode::Burst(3),
    Mode::Burst(5),
];

enum Now {
    /// The sensor is off; true once the screen has said so
    Off(bool),
    Live,
    Counting {
        end: Micros,
        /// Seconds, as shown
        left: u64,
    },
    Shooting {
        left: u8,
        photos: Vec<Vec<u8>>,
    },
    /// The last photo, once it is on the card
    Kept {
        photo: Vec<u8>,
        number: u32,
        until: Micros,
    },
}

const SHOW_PHOTO: Micros = Micros::from_millis(1200);
/// Hertz and milliseconds
const SHOT: (u32, u32) = (2400, 40);
const TICK: (u32, u32) = (880, 60);
/// Of the live picture in a row, until the screen gives up
const MOST_FAILURES: u8 = 3;
/// The zoom moves once for so many repeats of a held key
const SLOWLY: u8 = 4;

pub struct Camera {
    now: Now,
    mode: usize,
    effect: usize,
    zoom: usize,
    /// Repeats of the key that is down: then it is for the zoom, and not for the effect
    repeats: u8,
    failures: u8,
    /// The next photo's number, and the card that it is for
    next: Option<(u32, u32)>,
}

impl Camera {
    pub fn open(_: Look, _: fn(&Texts) -> &'static str) -> Box<dyn Screen> {
        Box::new(Camera {
            now: Now::Off(false),
            mode: 0,
            effect: 0,
            zoom: 0,
            repeats: 0,
            failures: 0,
            next: None,
        })
    }
    fn effect(&self) -> Effect {
        Effect::ALL[self.effect]
    }

    /// The camera's key.
    fn go(&mut self, cx: &mut Context) -> Action {
        if !cx.board.files().present() {
            return Action::Say(|t| t.no_card);
        }
        self.now = match MODES[self.mode] {
            Mode::Timer(s) => Now::Counting {
                end: cx.now + Micros::from_secs(s as u64),
                left: s as u64 + 1,
            },
            Mode::One => Camera::shooting(1),
            Mode::Burst(n) => Camera::shooting(n),
        };
        Action::Draw
    }
    fn shooting(left: u8) -> Now {
        Now::Shooting {
            left,
            photos: Vec::new(),
        }
    }

    fn keep(&mut self, photos: Vec<Vec<u8>>, cx: &mut Context) -> Result<Now, FileError> {
        let mut last = None;
        for photo in photos {
            let number = self.put(&photo, cx)?;
            last = Some((photo, number));
        }
        let (photo, number) = last.ok_or(FileError::Failed)?;
        Ok(Now::Kept {
            photo,
            number,
            until: cx.board.now() + SHOW_PHOTO,
        })
    }
    /// Gives the photo's number. No file that is there already is written over.
    fn put(&mut self, photo: &[u8], cx: &mut Context) -> Result<u32, FileError> {
        let files = cx.board.files();
        for _ in 0..2 {
            let number = match self.next {
                Some((number, card)) if card == cx.card => number,
                _ => match files.list(photo::FOLDER) {
                    Ok(names) => photo::next(names.iter().map(|n| n.as_str())).ok_or(FileError::Full)?,
                    Err(FileError::NotFound) => 0,
                    Err(e) => return Err(e),
                },
            };
            match files.add(&photo::path(number), photo) {
                // Another card than thought, or the numbers are used up
                Err(FileError::Exists) => self.next = None,
                Err(e) => {
                    self.next = None;
                    return Err(e);
                }
                Ok(()) => {
                    // The last number has none after it: the next photo looks for a gap
                    self.next = photo::after(number).map(|n| (n, cx.card));
                    return Ok(number);
                }
            }
        }
        Err(FileError::Failed)
    }
}

const BOTTOM: Area = Area::new(0, H - 28, W, 28);
const MIDDLE: i32 = H - 14;

impl Screen for Camera {
    fn backdrop(&mut self, board: &mut dyn Board) -> bool {
        let lens = board.lens();
        match &self.now {
            Now::Off(_) => false,
            Now::Kept { photo, .. } => lens.view(photo),
            _ => {
                let good = lens.live(self.zoom, self.effect());
                self.failures = if good { 0 } else { self.failures + 1 };
                good
            }
        }
    }
    fn draw(&self, c: &mut Canvas, v: &View) {
        let t = v.texts();
        if let Now::Off(_) = self.now {
            return c.centred(&art::TEXT, W / 2, H / 2, t.one_moment, WHITE);
        }
        c.shade(Area::new(0, 0, W, BAR + 2));
        c.shade(BOTTOM);
        match &self.now {
            Now::Kept { number, .. } => {
                let name = photo::title(*number);
                let x = W / 2 - art::TEXT.width(&name) / 2;
                c.picture(Picture::Check, PictureSize::Small, x - 16, MIDDLE, GREEN);
                return c.centred(&art::TEXT, W / 2, MIDDLE, &name, WHITE);
            }
            Now::Counting { left, .. } => {
                let around = Area::new(W / 2 - 50, H / 2 - 50, 100, 100);
                c.shade(around);
                c.centred(&art::HUGE, W / 2, H / 2, &format!("{left}"), WHITE);
            }
            _ => {}
        }
        let (picture, words) = match MODES[self.mode] {
            Mode::One => (Picture::Camera, String::new()),
            Mode::Timer(s) => (Picture::StopWatch, format!("{s} s")),
            Mode::Burst(n) => (Picture::Album, format!("×{n}")),
        };
        c.picture(picture, PictureSize::Small, 19, MIDDLE, RED);
        c.text(&art::TEXT, 34, MIDDLE - art::TEXT.height / 2, &words, WHITE);
        let zoom = &ZOOMS[self.zoom];
        let (w, h) = zoom.photo;
        let x = W - 10 - art::SMALL.width(&format!("{w}×{h}"));
        c.text(
            &art::SMALL,
            x,
            MIDDLE - art::SMALL.height / 2,
            &format!("{w}×{h}"),
            GREY,
        );
        if self.zoom > 0 {
            c.ending(&art::TEXT, x - 8, MIDDLE, zoom.label, YELLOW);
        }
        let name = match self.effect() {
            Effect::None => return,
            Effect::Grey => t.grey,
            Effect::Sepia => t.sepia,
            Effect::Negative => t.negative,
            Effect::Strong => t.strong,
            Effect::Warm => t.warm,
            Effect::Cold => t.cold,
        };
        c.centred(&art::TEXT, W / 2 - 14, MIDDLE, name, WHITE);
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        if let Input::Press(_) = input {
            self.repeats = 0;
        }
        match (&self.now, input) {
            (Now::Off(_) | Now::Shooting { .. }, _) => return Action::None,
            (Now::Counting { .. }, Input::Press(_)) => {
                self.now = Now::Live;
                // Its end is for nothing else
                self.repeats = 1;
                return Action::Draw;
            }
            (Now::Counting { .. }, _) => return Action::None,
            (Now::Kept { .. }, Input::Press(_)) => self.now = Now::Live,
            _ => {}
        }
        match input {
            Input::Press(Key::Shutter) => return self.go(cx),
            Input::Press(Key::Ok) => self.mode = (self.mode + 1) % MODES.len(),
            Input::Click(key @ (Key::Left | Key::Right)) if self.repeats == 0 => {
                let n = Effect::ALL.len();
                let step = if key == Key::Left { n - 1 } else { 1 };
                self.effect = (self.effect + step) % n;
            }
            Input::Repeat(key @ (Key::Left | Key::Right)) => {
                if self.repeats.is_multiple_of(SLOWLY) {
                    self.zoom = match key {
                        Key::Left => self.zoom.saturating_sub(1),
                        _ => (self.zoom + 1).min(ZOOMS.len() - 1),
                    };
                }
                self.repeats = (self.repeats % SLOWLY) + 1;
            }
            _ => return Action::None,
        }
        Action::Draw
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        if self.failures >= MOST_FAILURES {
            return Action::BackSaying(|t| t.lens_fails);
        }
        match &mut self.now {
            Now::Off(shown @ false) => *shown = true,
            Now::Off(_) => {
                if !cx.board.lens().open() {
                    return Action::BackSaying(|t| t.lens_fails);
                }
                self.now = Now::Live;
            }
            Now::Live => {}
            Now::Counting { end, left } => {
                let now = (end.0.saturating_sub(cx.now.0)).div_ceil(1_000_000);
                if now == 0 {
                    self.now = Camera::shooting(1);
                } else if now != *left {
                    *left = now;
                    cx.board.tone(TICK.0, TICK.1);
                }
            }
            Now::Shooting { left, photos } => {
                cx.board.tone(SHOT.0, SHOT.1);
                match cx.board.lens().shoot(self.zoom, Effect::ALL[self.effect]) {
                    Some(photo) => photos.push(photo),
                    None => {
                        self.now = Now::Live;
                        return Action::Say(|t| t.photo_fails);
                    }
                }
                *left -= 1;
                if *left > 0 {
                    return Action::Draw;
                }
                let photos = core::mem::take(photos);
                self.now = Now::Live;
                match self.keep(photos, cx) {
                    Ok(now) => self.now = now,
                    Err(FileError::NoCard) => return Action::Say(|t| t.no_card),
                    Err(FileError::Full) => return Action::Say(|t| t.card_full),
                    Err(_) => return Action::Say(|t| t.photo_fails),
                }
            }
            Now::Kept { until, .. } => {
                if cx.now < *until {
                    return Action::None;
                }
                self.now = Now::Live;
            }
        }
        Action::Draw
    }
    fn leave(&mut self, board: &mut dyn Board) {
        board.lens().close()
    }
    fn allows_projector(&self) -> bool {
        false
    }
    fn keeps_awake(&self) -> bool {
        matches!(self.now, Now::Counting { .. })
    }
}
