//! Plays a video. The sound is the clock; a picture that comes too late is left out.
use super::*;
use crate::board::FileError;
use crate::draw::{PictureSize, H};
use crate::film::Film;
use crate::settings::Item;
use alloc::vec::Vec;
use h92::keys::Key;

/// How long the bars stay after a key
pub const INFO: Micros = Micros::from_millis(3000);
/// How far Left and Right go
const JUMP: u64 = 5_000_000;
/// Samples read at a time
const PIECE: usize = 2048;

enum Now {
    /// Not open yet; true once the screen has said so
    Opening(bool),
    Plays,
    Paused,
}

pub struct Player {
    path: String,
    now: Now,
    film: Option<Film>,
    /// Where it is, in microseconds, and when that was so
    at: u64,
    since: Micros,
    /// The next sound sample to hand over
    sample: u32,
    /// The picture on the screen, and its number
    jpeg: Vec<u8>,
    shown: Option<usize>,
    info_until: Micros,
    info: bool,
}

impl Player {
    pub fn new(path: String) -> Player {
        Player {
            path,
            now: Now::Opening(false),
            film: None,
            at: 0,
            since: Micros(0),
            sample: 0,
            jpeg: Vec::new(),
            shown: None,
            info_until: Micros(0),
            info: true,
        }
    }
    fn open(&mut self, cx: &mut Context) -> Result<(), FileError> {
        let mut film = Film::open(cx.board.files().open(&self.path)?)?;
        film.read_index()?;
        self.film = Some(film);
        self.now = Now::Plays;
        self.since = cx.board.now();
        self.info_until = self.since + INFO;
        Ok(())
    }
    /// Goes on by the time that has passed, and by what was heard. Hands over more sound.
    fn play(&mut self, cx: &mut Context) -> Result<(), FileError> {
        let Some(film) = &mut self.film else { return Ok(()) };
        let now = cx.board.now();
        let passed = (now - self.since).0;
        self.since = now;
        let Some(rate) = film.sound_rate() else {
            self.at += passed;
            return Ok(());
        };
        let speaker = cx.board.speaker();
        match speaker.waiting() as u32 {
            // The start, the end of the sound, or a slow card: from here on again. One sample can stay behind
            0 | 1 => {
                self.at += passed;
                self.sample = (self.at as u128 * rate as u128 / 1_000_000) as u32;
                let sound = film.sound(self.sample, PIECE)?;
                if sound.is_empty() {
                    return Ok(());
                }
                if speaker.room() == 0 {
                    speaker.open(rate);
                }
                self.sample += sound.len() as u32;
                speaker.write(&sound);
            }
            n => self.at = self.at.max((self.sample - n) as u64 * 1_000_000 / rate as u64),
        }
        while speaker.room() >= PIECE {
            let sound = film.sound(self.sample, PIECE)?;
            if sound.is_empty() {
                break;
            }
            self.sample += sound.len() as u32;
            speaker.write(&sound);
        }
        Ok(())
    }
    /// Reads the picture that is due. True if it is another one.
    fn turn(&mut self) -> Result<bool, FileError> {
        let Some(film) = &mut self.film else { return Ok(false) };
        let due = film.picture_at(self.at);
        if self.shown == Some(due) {
            return Ok(false);
        }
        self.shown = Some(due);
        let jpeg = film.picture(due)?;
        if jpeg.is_empty() {
            return Ok(false);
        }
        self.jpeg = jpeg;
        Ok(true)
    }
    fn jump(&mut self, forward: bool, cx: &mut Context) {
        let end = self.film.as_ref().map_or(0, |f| f.millis() * 1000);
        self.at = if forward {
            // A moment of the end is left to see
            (self.at + JUMP).min(end.saturating_sub(500_000)).max(self.at)
        } else {
            self.at.saturating_sub(JUMP)
        };
        self.since = cx.board.now();
        cx.board.speaker().close();
    }
}

impl Screen for Player {
    fn backdrop(&mut self, board: &mut dyn Board) -> bool {
        !self.jpeg.is_empty() && board.lens().view(&self.jpeg)
    }
    fn draw(&self, c: &mut Canvas, v: &View) {
        let Some(film) = &self.film else {
            return c.centred(&art::TEXT, W / 2, H / 2, v.texts().one_moment, WHITE);
        };
        if !self.info {
            return;
        }
        c.shade(Area::new(0, 0, W, BAR + 2));
        c.shade(Area::new(0, H - 44, W, 44));
        let (row, all) = (H - 16, film.millis() / 1000);
        // What the check mark does now
        let sign = if let Now::Paused = self.now {
            Picture::Play
        } else {
            Picture::Pause
        };
        c.picture(sign, PictureSize::Small, 19, row, ORANGE);
        let at = self.at / 1_000_000;
        let time = format!("{} / {}", minutes_seconds(at.min(all)), minutes_seconds(all));
        c.text(&art::TEXT, 36, row - art::TEXT.height / 2, &time, WHITE);
        let volume = format!("{}", v.settings.get(Item::Volume));
        c.ending(&art::TEXT, W - 12, row, &volume, WHITE);
        c.picture(Picture::Speaker, PictureSize::Small, W - 48, row, GREY);
        let line = Area::new(12, H - 36, W - 24, 6);
        c.round(line, 3, GREY);
        let done = (line.w as u64 * self.at / (film.millis() * 1000).max(1)) as i32;
        c.round(Area::new(line.x, line.y, done.clamp(6, line.w), line.h), 3, ORANGE);
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        if let Now::Opening(_) = self.now {
            return Action::None;
        }
        self.info = true;
        self.info_until = cx.now + INFO;
        let louder = |cx: &mut Context, step: i8| {
            let volume = cx.settings.get(Item::Volume).saturating_add_signed(step);
            cx.settings.set(Item::Volume, volume.min(10));
        };
        match input {
            Input::Press(Key::Ok) => match self.now {
                Now::Paused => {
                    self.since = cx.board.now();
                    self.now = Now::Plays;
                }
                _ => {
                    cx.board.speaker().close();
                    self.now = Now::Paused;
                }
            },
            Input::Press(key @ (Key::Left | Key::Right)) | Input::Repeat(key @ (Key::Left | Key::Right)) => {
                self.jump(key == Key::Right, cx)
            }
            Input::Press(Key::Shutter) | Input::Repeat(Key::Shutter) => louder(cx, -1),
            // Its long press is the projector's
            Input::Click(Key::Projector) => louder(cx, 1),
            _ => {}
        }
        Action::Draw
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        let done = match self.now {
            Now::Opening(false) => {
                self.now = Now::Opening(true);
                return Action::Draw;
            }
            Now::Opening(true) => self.open(cx),
            Now::Plays => self.play(cx),
            Now::Paused => Ok(()),
        };
        let turned = match done.and_then(|()| self.turn()) {
            Ok(turned) => turned,
            Err(_) => return Action::BackSaying(|t| t.not_played),
        };
        if self.film.as_ref().is_some_and(|f| self.at >= f.millis() * 1000) {
            return Action::Back;
        }
        let info = cx.now < self.info_until || matches!(self.now, Now::Paused);
        if core::mem::replace(&mut self.info, info) != info || turned {
            return Action::Draw;
        }
        Action::None
    }
    fn leave(&mut self, board: &mut dyn Board) {
        board.speaker().close();
    }
    fn hides_bar(&self) -> bool {
        !self.info
    }
    fn keeps_awake(&self) -> bool {
        matches!(self.now, Now::Plays)
    }
}
