//! Video: the live picture, and films with sound on the card.
use super::keep::Counter;
use super::*;
use crate::art;
use crate::board::FileError;
use crate::draw::{Area, PictureSize, H, W};
use crate::names::VIDEOS;
use crate::photo::{label, Effect, Size};
use crate::settings::Item;
use alloc::vec::Vec;
use h92::keys::Key;

enum Now {
    /// The sensor is off; true once the screen has said so
    Off(bool),
    Live,
    Filming {
        number: u32,
        /// Of this file
        millis: u32,
        looked: Micros,
        /// Turns: the screen has every second picture only, so that the card gets them all
        turns: u32,
    },
    /// The last one is on the card
    Kept {
        number: u32,
        until: Micros,
    },
}

const SHOW_NAME: Micros = Micros::from_millis(1500);
/// Hertz and milliseconds
const STARTS: (u32, u32) = (1600, 60);
const ENDS: (u32, u32) = (800, 120);
/// Free bytes on the card: to start, and to go on
const TO_START: u64 = 16 << 20;
const TO_GO_ON: u64 = 6 << 20;
/// How often it asks for them
const LOOK: Micros = Micros::from_secs(1);
/// Minutes in a file if the recording is not a loop
const LONGEST: u64 = 10;
const MOST_FAILURES: u8 = 3;

pub struct Video {
    now: Now,
    /// As it was chosen when the sensor was switched on
    size: Size,
    failures: u8,
    names: Counter,
    /// Files of this recording that a loop may delete, the oldest first
    pieces: Vec<u32>,
    /// Milliseconds of the files before this one
    before: u32,
}

impl Video {
    pub fn open(_: Look, _: fn(&Texts) -> &'static str) -> Box<dyn Screen> {
        Box::new(Video {
            now: Now::Off(false),
            size: Size::default(),
            failures: 0,
            names: Counter::new(&VIDEOS),
            pieces: Vec::new(),
            before: 0,
        })
    }

    fn start(&mut self, cx: &mut Context) -> Result<(), FileError> {
        self.make_room(cx, TO_START)?;
        let number = self.names.create(cx, |cx, path| cx.board.recorder().start(path))?;
        self.now = Now::Filming {
            number,
            millis: 0,
            looked: cx.board.now(),
            turns: 0,
        };
        Ok(())
    }
    /// A loop deletes its own oldest files, and no others.
    fn make_room(&mut self, cx: &mut Context, bytes: u64) -> Result<(), FileError> {
        while cx.board.files().free()? < bytes {
            if cx.settings.minutes(Item::Loop) == 0 || self.pieces.is_empty() {
                return Err(FileError::Full);
            }
            let oldest = self.pieces.remove(0);
            cx.board.files().delete(&VIDEOS.path(oldest))?;
        }
        Ok(())
    }
    fn roll(&mut self, cx: &mut Context) -> Result<(), FileError> {
        let Now::Filming {
            number,
            millis,
            looked,
            turns,
        } = &mut self.now
        else {
            return Ok(());
        };
        *turns += 1;
        *millis = cx.board.recorder().roll()?;
        let (number, passed) = (*number, *millis as u64);
        if cx.now - *looked >= LOOK {
            *looked = cx.now;
            self.make_room(cx, TO_GO_ON)?;
        }
        let minutes = match cx.settings.minutes(Item::Loop) {
            0 => LONGEST,
            n => n,
        };
        if passed >= minutes * 60_000 {
            cx.board.recorder().stop()?;
            self.before += passed as u32;
            self.pieces.push(number);
            return self.start(cx);
        }
        Ok(())
    }
    fn stop(&mut self, cx: &mut Context) -> Result<(), FileError> {
        let Now::Filming { number, .. } = self.now else {
            return Ok(());
        };
        self.now = Now::Live;
        self.before = 0;
        self.pieces.clear();
        cx.board.recorder().stop()?;
        cx.board.tone(ENDS.0, ENDS.1);
        self.now = Now::Kept {
            number,
            until: cx.board.now() + SHOW_NAME,
        };
        Ok(())
    }
    /// What cannot go on ends; what there is of the film is kept.
    fn told(&mut self, done: Result<(), FileError>, cx: &mut Context) -> Action {
        let Err(why) = done else { return Action::Draw };
        let filming = matches!(self.now, Now::Filming { .. });
        let kept = self.stop(cx);
        Action::Say(match (why, kept) {
            (FileError::NoCard, _) => |t| t.no_card,
            (FileError::Full, _) => |t| t.card_full,
            (_, Ok(())) if filming => |t| t.video_fails,
            _ => |t| t.video_lost,
        })
    }
}

const MIDDLE: i32 = H - 14;

impl Screen for Video {
    fn backdrop(&mut self, board: &mut dyn Board) -> bool {
        if let Now::Off(_) = self.now {
            return false;
        }
        let good = board.lens().live(0, Effect::None);
        self.failures = if good { 0 } else { self.failures + 1 };
        good
    }
    fn draw(&self, c: &mut Canvas, v: &View) {
        let t = v.texts();
        if let Now::Off(_) = self.now {
            return c.centred(&art::TEXT, W / 2, H / 2, t.one_moment, WHITE);
        }
        c.shade(Area::new(0, 0, W, BAR + 2));
        c.shade(Area::new(0, H - 28, W, 28));
        match &self.now {
            Now::Kept { number, .. } => {
                let name = VIDEOS.title(*number);
                let x = W / 2 - art::TEXT.width(&name) / 2;
                c.picture(Picture::Check, PictureSize::Small, x - 16, MIDDLE, GREEN);
                return c.centred(&art::TEXT, W / 2, MIDDLE, &name, WHITE);
            }
            Now::Filming { millis, .. } => {
                let all = (self.before + millis) as u64;
                // Half a second lit, half a second dark
                if all % 1000 < 500 {
                    c.round(Area::new(12, MIDDLE - 7, 14, 14), 7, RED);
                }
                c.text(
                    &art::TEXT,
                    34,
                    MIDDLE - art::TEXT.height / 2,
                    &minutes_seconds(all / 1000),
                    WHITE,
                );
            }
            _ => c.picture(Picture::Video, PictureSize::Small, 19, MIDDLE, ORANGE),
        }
        let pixels = label(self.size.pixels());
        let x = W - 10 - art::SMALL.width(&pixels);
        c.text(&art::SMALL, x, MIDDLE - art::SMALL.height / 2, &pixels, GREY);
        if v.settings.minutes(Item::Loop) > 0 {
            let minutes = Item::Loop.label(v.settings.get(Item::Loop), t);
            c.picture(Picture::Loop, PictureSize::Small, W / 2 - 38, MIDDLE, YELLOW);
            c.text(&art::TEXT, W / 2 - 24, MIDDLE - art::TEXT.height / 2, &minutes, WHITE);
        }
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        if !matches!(input, Input::Press(Key::Shutter | Key::Ok)) {
            return Action::None;
        }
        let done = match self.now {
            Now::Off(_) => return Action::None,
            Now::Filming { .. } => self.stop(cx),
            _ => {
                cx.board.tone(STARTS.0, STARTS.1);
                self.start(cx)
            }
        };
        self.told(done, cx)
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        if self.failures >= MOST_FAILURES {
            return Action::BackSaying(|t| t.lens_fails);
        }
        match &self.now {
            Now::Off(false) => self.now = Now::Off(true),
            Now::Off(true) => {
                // The first question for the free space can take seconds: not when the film should start
                let _ = cx.board.files().free();
                self.size = Size::of(cx.settings.get(Item::VideoSize));
                if !cx.board.lens().open(self.size) {
                    return Action::BackSaying(|t| t.lens_fails);
                }
                self.now = Now::Live;
            }
            Now::Live => {}
            Now::Filming { turns, .. } => {
                let draws = turns % 2 == 0;
                let done = self.roll(cx);
                if done.is_ok() && !draws {
                    return Action::None;
                }
                return self.told(done, cx);
            }
            Now::Kept { until, .. } if cx.now >= *until => self.now = Now::Live,
            Now::Kept { .. } => {}
        }
        Action::Draw
    }
    fn leave(&mut self, board: &mut dyn Board) {
        if let Now::Filming { .. } = self.now {
            let _ = board.recorder().stop();
        }
        board.lens().close()
    }
    fn keeps_awake(&self) -> bool {
        matches!(self.now, Now::Filming { .. })
    }
    /// It would be heard in the film
    fn holds_alarm(&self) -> bool {
        self.keeps_awake()
    }
}
