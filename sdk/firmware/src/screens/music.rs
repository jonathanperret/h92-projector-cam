//! Music: the MP3 files of the card in a list, and the one that plays. It goes on to the next by itself, and in the dark.
use super::rows::{draw_list, round_trip, Mark, Row};
use super::*;
use crate::board::FileError;
use crate::input::step_of;
use crate::names;
use crate::song::{Song, Step, FRAME};
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::Cell;
use h92::keys::Key;

/// The stock firmware makes both folders
const FOLDERS: [(&str, Picture); 2] = [("MP3", Picture::Music), ("STORY", Picture::Language)];
/// How far Left and Right go while they are held
const JUMP: u64 = 5000;
/// Later than this, Left goes to the start of the song first
const START: u64 = 3000;
/// After a jump there is no sound until the key has done with jumping
const SETTLE: Micros = Micros::from_millis(200);
/// How long it says that a song cannot be played, before it goes on
const PASS_OVER: Micros = Micros::from_secs(2);
/// How long it lets be what plays, once enough waits to be heard: less than any frame lasts
const REST: Micros = Micros::from_millis(5);
/// Frames decoded in a turn: more than are heard in it, and the keys do not wait
const AT_ONCE: usize = 2;

struct Track {
    folder: usize,
    name: String,
}
impl Track {
    fn picture(&self) -> Picture {
        FOLDERS[self.folder].1
    }
}
enum List {
    /// Not read yet; true once the screen has said so
    Reading(bool),
    Read(Result<Rc<[Track]>, FileError>),
}

pub struct Music {
    look: Look,
    list: List,
    /// The player moves it too
    chosen: Rc<Cell<usize>>,
    /// Which card was read: [`Context::card`]
    card: u32,
}
impl Music {
    pub fn open(look: Look, _: fn(&Texts) -> &'static str) -> Box<dyn Screen> {
        Box::new(Music {
            look,
            list: List::Reading(false),
            chosen: Rc::default(),
            card: 0,
        })
    }
}

fn read_list(cx: &mut Context) -> Result<Rc<[Track]>, FileError> {
    let mut all = Vec::new();
    for (folder, (path, _)) in FOLDERS.iter().enumerate() {
        let mut names = match cx.board.files().list(path) {
            Ok(names) => names,
            Err(FileError::NotFound) => continue,
            Err(e) => return Err(e),
        };
        names.retain(|n| names::is_kind(n, &["mp3"]));
        names.sort_by_cached_key(|n| n.to_lowercase());
        all.extend(names.into_iter().map(|name| Track { folder, name }));
    }
    Ok(all.into())
}

impl Screen for Music {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let t = v.texts();
        let words = match &self.list {
            List::Reading(_) => t.one_moment,
            List::Read(Ok(tracks)) if !tracks.is_empty() => {
                return draw_list(c, t.music, self.look, tracks.len(), self.chosen.get(), |i| Row {
                    mark: Mark::Picture(tracks[i].picture()),
                    colour: self.look.colour,
                    text: names::title(&tracks[i].name),
                    value: String::new(),
                })
            }
            List::Read(Ok(_)) => t.no_music,
            List::Read(Err(FileError::NoCard)) => t.no_card,
            List::Read(Err(_)) => t.card_fails,
        };
        c.round(Area::new(W / 2 - 42, 42, 84, 84), 22, self.look.colour);
        c.picture(self.look.picture, PictureSize::Large, W / 2, 84, BLACK);
        c.centred(&art::BIG, W / 2, 156, t.music, self.look.colour);
        c.centred(&art::TEXT, W / 2, 196, words, WHITE);
    }
    fn input(&mut self, input: Input, _: &mut Context) -> Action {
        let List::Read(Ok(tracks)) = &self.list else {
            return Action::None;
        };
        if tracks.is_empty() {
            return Action::None;
        }
        if let Some(step) = step_of(input) {
            self.chosen.set(round_trip(self.chosen.get(), step, tracks.len()));
            return Action::Draw;
        }
        match input {
            Input::Press(Key::Ok) => Action::Open(Box::new(Player {
                look: self.look,
                tracks: tracks.clone(),
                at: self.chosen.clone(),
                card: self.card,
                now: Now::Opening(false),
                song: None,
                opened: false,
                handed: 0,
                last: Vec::new(),
                again: Vec::new(),
                from: Micros(0),
                moved: false,
                second: 0,
            })),
            _ => Action::None,
        }
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        match &mut self.list {
            List::Reading(shown @ false) => *shown = true,
            List::Reading(_) => {
                self.card = cx.card;
                let list = read_list(cx);
                let last = list.as_ref().map_or(0, |l| l.len().saturating_sub(1));
                self.chosen.set(self.chosen.get().min(last));
                self.list = List::Read(list);
            }
            // Another card, or none
            List::Read(_) if self.card != cx.card => self.list = List::Reading(false),
            List::Read(_) => return Action::None,
        }
        Action::Draw
    }
}

enum Now {
    /// Not open yet; true once the screen has said so
    Opening(bool),
    Plays,
    Paused,
    /// Cannot be played: the next one comes then
    Broken(Micros),
}

struct Player {
    look: Look,
    tracks: Rc<[Track]>,
    at: Rc<Cell<usize>>,
    card: u32,
    now: Now,
    song: Option<Song>,
    /// The loudspeaker is
    opened: bool,
    /// Where in the song the samples end that were handed over, in samples
    handed: u64,
    /// The end of them: a pause gives back what was not heard
    last: Vec<i16>,
    /// To be handed over once more
    again: Vec<i16>,
    /// Not before
    from: Micros,
    /// The key that is down has jumped: when it is let go, the song stays
    moved: bool,
    /// Shown
    second: u64,
}

impl Player {
    fn go(&mut self, to: usize, cx: &mut Context) {
        self.silence(cx.board);
        self.at.set(to);
        self.song = None;
        self.again.clear();
        self.handed = 0;
        self.now = Now::Opening(false);
    }
    fn millis(&self, samples: u64) -> u64 {
        samples * 1000 / self.song.as_ref().map_or(1, |s| s.rate() as u64)
    }
    /// What is heard now, in milliseconds
    fn position(&self, board: &mut dyn Board) -> u64 {
        let waiting = if self.opened { board.speaker().waiting() } else { 0 };
        self.millis(self.handed.saturating_sub(waiting as u64))
    }
    /// Stops at once, and keeps what was not heard.
    fn silence(&mut self, board: &mut dyn Board) {
        if core::mem::take(&mut self.opened) {
            let speaker = board.speaker();
            let waiting = speaker.waiting().min(self.last.len());
            speaker.close();
            self.handed -= waiting as u64;
            // What waits here comes after it
            let mut again = self.last.split_off(self.last.len() - waiting);
            again.append(&mut self.again);
            self.again = again;
        }
        self.last.clear();
    }
    fn hand(&mut self, samples: &[i16], speaker: &mut dyn crate::board::Speaker, room: usize) {
        speaker.write(samples);
        self.handed += samples.len() as u64;
        if self.last.len() + samples.len() > 2 * room {
            self.last.drain(..self.last.len().saturating_sub(room));
        }
        self.last.extend_from_slice(samples);
    }
    /// Decodes a little more. True at the end of the song, once all of it was heard.
    fn play(&mut self, cx: &mut Context) -> Result<bool, FileError> {
        let Some(mut song) = self.song.take() else {
            return Ok(true);
        };
        let speaker = cx.board.speaker();
        if !self.opened {
            speaker.open(song.rate());
            self.opened = true;
        }
        let room = song.rate() as usize / 2;
        let again = core::mem::take(&mut self.again);
        self.hand(&again, speaker, room);
        let mut done = Ok(false);
        for _ in 0..AT_ONCE {
            if speaker.room() < FRAME {
                self.from = cx.now + REST;
                break;
            }
            match song.step() {
                Ok(Step::Sound(s)) => self.hand(s, speaker, room),
                Ok(Step::Nothing) => {}
                // One sample can stay behind
                Ok(Step::End) => done = Ok(speaker.waiting() <= 1),
                Err(e) => done = Err(e),
            }
        }
        self.song = Some(song);
        done
    }
    fn jump(&mut self, forward: bool, cx: &mut Context) {
        let at = self.position(cx.board);
        self.silence(cx.board);
        self.again.clear();
        let Some(song) = &mut self.song else { return };
        let to = if forward {
            // A moment of the end is left to hear
            (at + JUMP).min(song.millis().saturating_sub(1000)).max(at)
        } else {
            at.saturating_sub(JUMP)
        };
        song.jump(to);
        self.handed = to * song.rate() as u64 / 1000;
        self.from = cx.now + SETTLE;
    }
    fn failed(&mut self, e: FileError, cx: &mut Context) -> Action {
        if e == FileError::NoCard {
            return Action::BackSaying(|t| t.no_card);
        }
        self.silence(cx.board);
        self.song = None;
        self.now = Now::Broken(cx.board.now() + PASS_OVER);
        Action::Draw
    }
    /// After the last one, back to the list
    fn next(&mut self, cx: &mut Context) -> Action {
        let next = self.at.get() + 1;
        if next >= self.tracks.len() {
            return Action::Back;
        }
        self.go(next, cx);
        Action::Draw
    }
}

impl Screen for Player {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let Some(track) = self.tracks.get(self.at.get()) else {
            return;
        };
        let (t, colour) = (v.texts(), self.look.colour);
        let broken = matches!(self.now, Now::Broken(_));
        c.round(
            Area::new(W / 2 - 42, 38, 84, 84),
            22,
            if broken { GREY } else { colour },
        );
        c.picture(track.picture(), PictureSize::Large, W / 2, 80, BLACK);
        c.picture(Picture::Left, PictureSize::Middle, W / 2 - 84, 80, GREY);
        c.picture(Picture::Right, PictureSize::Middle, W / 2 + 84, 80, GREY);
        let title = names::title(&track.name);
        if art::BIG.width(title) <= W - 16 {
            c.centred(&art::BIG, W / 2, 144, title, colour);
        } else {
            c.centred(&art::TEXT, W / 2, 144, &art::TEXT.fitted(title, W - 16), colour);
        }
        let place = format!("{}/{}", self.at.get() + 1, self.tracks.len());
        c.centred(&art::TEXT, W / 2, 174, &place, GREY);
        match (&self.now, &self.song) {
            (Now::Broken(_), _) => c.centred(&art::TEXT, W / 2, H - 24, t.not_played, WHITE),
            (_, Some(song)) => {
                let paused = matches!(self.now, Now::Paused);
                draw_progress(c, v, colour, paused, self.second * 1000, song.millis());
            }
            _ => c.centred(&art::TEXT, W / 2, H - 24, t.one_moment, WHITE),
        }
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        if let Input::Press(_) = input {
            self.moved = false;
        }
        let (at, count) = (self.at.get(), self.tracks.len());
        match input {
            Input::Press(Key::Ok) => match self.now {
                Now::Paused => self.now = Now::Plays,
                Now::Plays => {
                    self.silence(cx.board);
                    self.now = Now::Paused;
                }
                _ => return Action::None,
            },
            // Not when it goes down: held, it moves in the song
            Input::Click(Key::Left) if !self.moved => {
                let begun = self.song.is_some() && self.position(cx.board) > START;
                self.go(if begun { at } else { round_trip(at, -1, count) }, cx)
            }
            Input::Click(Key::Right) if !self.moved => self.go(round_trip(at, 1, count), cx),
            Input::Repeat(key @ (Key::Left | Key::Right)) if self.song.is_some() => {
                self.moved = true;
                self.jump(key == Key::Right, cx);
                self.second = self.position(cx.board) / 1000;
            }
            Input::Press(Key::Shutter) | Input::Repeat(Key::Shutter) => louder(cx, -1),
            // Its long press is the projector's
            Input::Click(Key::Projector) => louder(cx, 1),
            _ => return Action::None,
        }
        Action::Draw
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        if self.card != cx.card {
            return Action::Back;
        }
        match self.now {
            Now::Opening(false) => {
                self.now = Now::Opening(true);
                self.second = 0;
                return Action::Draw;
            }
            Now::Opening(true) => {
                let Some(track) = self.tracks.get(self.at.get()) else {
                    return Action::Back;
                };
                let path = format!("{}/{}", FOLDERS[track.folder].0, track.name);
                match cx.board.files().open(&path).and_then(Song::open) {
                    Ok(song) => self.song = Some(song),
                    Err(e) => return self.failed(e, cx),
                }
                self.now = Now::Plays;
                return Action::Draw;
            }
            Now::Broken(until) if cx.now >= until => return self.next(cx),
            Now::Plays if cx.now >= self.from => match self.play(cx) {
                Ok(false) => {}
                Ok(true) => return self.next(cx),
                Err(e) => return self.failed(e, cx),
            },
            _ => return Action::None,
        }
        let second = self.position(cx.board) / 1000;
        if core::mem::replace(&mut self.second, second) != second {
            return Action::Draw;
        }
        Action::None
    }
    fn leave(&mut self, board: &mut dyn Board) {
        board.speaker().close();
    }
    fn covered(&mut self, board: &mut dyn Board) {
        if let Now::Plays = self.now {
            self.silence(board);
            self.now = Now::Paused;
        }
    }
    fn keeps_on(&self) -> bool {
        !matches!(self.now, Now::Paused)
    }
}
