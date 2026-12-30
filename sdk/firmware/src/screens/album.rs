//! The album: photos, videos and favourites of the card, one at a time, each as large as the screen.
use super::grid::{entry, Entry, Grid};
use super::player::{Player, INFO};
use super::rows::round_trip;
use super::*;
use crate::board::FileError;
use crate::draw::{PictureSize, H};
use crate::favourites::{self, Favourites};
use crate::film::Film;
use crate::names::{PHOTOS, VIDEOS};
use alloc::string::ToString;
use alloc::vec::Vec;
use h92::keys::Key;

static ENTRIES: [Entry; 3] = [
    entry(
        Picture::Photo,
        YELLOW,
        |t| t.photos,
        |look, _| Album::open(Kind::Photos, look),
    ),
    entry(
        Picture::Video,
        ORANGE,
        |t| t.videos,
        |look, _| Album::open(Kind::Videos, look),
    ),
    entry(
        Picture::Star,
        PINK,
        |t| t.favourites,
        |look, _| Album::open(Kind::Favourites, look),
    ),
];
pub fn menu() -> Grid {
    Grid::new(&ENTRIES, 3)
}

/// Where the stock firmware puts the videos that it makes of photos
const CREATIONS: &str = "Myvideo";
/// The slide show starts by itself after this time without a key, as in the stock firmware
const SHOW_AFTER: Micros = Micros::from_secs(20);
const SHOW_EACH: Micros = Micros::from_secs(5);
const PASS_OVER: Micros = Micros::from_millis(200);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Photos,
    Videos,
    Favourites,
}
struct Item {
    folder: &'static str,
    name: String,
}
impl Item {
    fn path(&self) -> String {
        format!("{}/{}", self.folder, self.name)
    }
}
enum List {
    /// Not read yet; true once the screen has said so
    Reading(bool),
    Read(Result<Vec<Item>, FileError>),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Load {
    /// The screen has the new name, and still the old picture
    Due(bool),
    Shown,
    Broken,
}

struct Album {
    kind: Kind,
    look: Look,
    list: List,
    at: usize,
    /// Which card was read: [`Context::card`]
    card: u32,
    load: Load,
    /// What was made of the file last: the screen without the words
    picture: Vec<u16>,
    /// Of a video, in seconds
    length: u64,
    /// `None` if the list cannot be read: it is then not written either
    favourites: Option<Favourites>,
    /// The bars are shown
    info: bool,
    /// The last key
    touched: Micros,
    /// The slide show: when the next one comes, and whether a key has started it
    show: Option<(Micros, bool)>,
    /// To delete it? What is chosen
    asks: Option<bool>,
    /// The key that is down has done its work
    deaf: bool,
}

impl Album {
    fn open(kind: Kind, look: Look) -> Box<dyn Screen> {
        Box::new(Album {
            kind,
            look,
            list: List::Reading(false),
            at: 0,
            card: 0,
            load: Load::Due(false),
            picture: Vec::new(),
            length: 0,
            favourites: None,
            info: true,
            touched: Micros(0),
            show: None,
            asks: None,
            // The key that has opened it is still down
            deaf: true,
        })
    }
    fn items(&self) -> &[Item] {
        match &self.list {
            List::Read(Ok(items)) => items,
            _ => &[],
        }
    }
    fn has_star(&self) -> bool {
        let (item, list) = (self.items().get(self.at), &self.favourites);
        self.kind != Kind::Videos && item.zip(list.as_ref()).is_some_and(|(i, f)| f.has(&i.name))
    }

    fn read_list(&mut self, cx: &mut Context) -> Result<Vec<Item>, FileError> {
        let files = cx.board.files();
        self.favourites = match files.read(favourites::FILE) {
            Ok(d) => Some(Favourites::from_file(&d)),
            Err(FileError::NotFound) => Some(Favourites::default()),
            Err(_) => None,
        };
        let mut all = Vec::new();
        let folders: &[&str] = match self.kind {
            Kind::Videos => &[VIDEOS.folder, CREATIONS],
            _ => &[PHOTOS.folder],
        };
        for folder in folders {
            let mut names = match files.list(folder) {
                Ok(names) => names,
                Err(FileError::NotFound) => continue,
                Err(e) => return Err(e),
            };
            names.retain(|n| {
                let end = n.rsplit_once('.').map_or("", |n| n.1);
                let ends: &[&str] = match self.kind {
                    Kind::Videos => &["avi"],
                    _ => &["jpg", "jpeg"],
                };
                !n.starts_with('.') && ends.iter().any(|e| end.eq_ignore_ascii_case(e))
            });
            names.sort_unstable();
            all.extend(names.into_iter().map(|name| Item { folder, name }));
        }
        if self.kind == Kind::Favourites {
            // In the order in which they got their stars; those that are gone are passed over
            let find = |name: &str| all.binary_search_by(|i| i.name.as_str().cmp(name)).ok();
            let chosen = self.favourites.iter().flat_map(|f| f.names()).filter_map(find);
            let item = |i: usize| Item {
                folder: all[i].folder,
                name: all[i].name.clone(),
            };
            return Ok(chosen.map(item).collect());
        }
        Ok(all)
    }

    /// Puts the chosen one on the screen, and keeps what it looks like there.
    fn read_picture(&mut self, cx: &mut Context) -> Result<(), FileError> {
        let path = self.items().get(self.at).ok_or(FileError::NotFound)?.path();
        // Room for a large file
        self.picture = Vec::new();
        let file = match self.kind {
            Kind::Videos => {
                let mut film = Film::open(cx.board.files().open(&path)?)?;
                self.length = film.millis() / 1000;
                film.cover()?
            }
            _ => cx.board.files().read(&path)?,
        };
        if !cx.board.lens().view(&file) {
            return Err(FileError::Failed);
        }
        drop(file);
        self.picture = cx.board.frame().0.to_vec();
        Ok(())
    }

    fn go(&mut self, step: i32) {
        self.at = round_trip(self.at, step, self.items().len());
        self.load = Load::Due(false);
    }
    fn toggle_star(&mut self, cx: &mut Context) -> Action {
        let Some((name, path)) = self.items().get(self.at).map(|i| (i.name.clone(), i.path())) else {
            return Action::None;
        };
        let Some(list) = &mut self.favourites else {
            return Action::Say(|t| t.card_fails);
        };
        let before = list.clone();
        if !list.remove(&name) {
            let mut tail = [0; favourites::TAIL];
            let end = cx.board.files().open(&path).and_then(|mut f| {
                let at = f.size().saturating_sub(tail.len() as u64);
                f.read_at(at, &mut tail)
            });
            let note = end.map_or(0, |()| favourites::note(&tail));
            if PHOTOS.number(&name).is_none() || !list.add(&name, note) {
                return Action::Say(|t| t.no_star);
            }
        }
        match cx.board.files().write(favourites::FILE, &list.to_file()) {
            Ok(()) => Action::Draw,
            Err(e) => {
                // As the card has it
                *list = before;
                Action::Say(match e {
                    FileError::Full => |t| t.card_full,
                    FileError::NoCard => |t| t.no_card,
                    _ => |t| t.not_changed,
                })
            }
        }
    }
    fn delete(&mut self, cx: &mut Context) -> Action {
        let List::Read(Ok(items)) = &mut self.list else {
            return Action::None;
        };
        if cx.board.files().delete(&items[self.at].path()).is_err() {
            return Action::Say(|t| t.not_changed);
        }
        let gone = items.remove(self.at);
        self.at = self.at.min(items.len().saturating_sub(1));
        self.load = Load::Due(false);
        if self.kind != Kind::Videos {
            if let Some(list) = &mut self.favourites {
                if list.remove(&gone.name) && cx.board.files().write(favourites::FILE, &list.to_file()).is_err() {
                    return Action::Say(|t| t.not_changed);
                }
            }
        }
        Action::Draw
    }

    /// Without a picture: why.
    fn draw_words(&self, c: &mut Canvas, t: &Texts, words: &str) {
        let title = match self.kind {
            Kind::Photos => t.photos,
            Kind::Videos => t.videos,
            Kind::Favourites => t.favourites,
        };
        c.round(Area::new(W / 2 - 42, 42, 84, 84), 22, self.look.colour);
        c.picture(self.look.picture, PictureSize::Large, W / 2, 84, BLACK);
        c.centred(&art::BIG, W / 2, 156, title, self.look.colour);
        c.centred(&art::TEXT, W / 2, 196, words, WHITE);
    }
}

impl Screen for Album {
    fn backdrop(&mut self, board: &mut dyn Board) -> bool {
        let shown = !self.items().is_empty() && self.load != Load::Broken && !self.picture.is_empty();
        if shown {
            board.frame().0.copy_from_slice(&self.picture);
        }
        shown
    }
    fn draw(&self, c: &mut Canvas, v: &View) {
        let t = v.texts();
        let items = match &self.list {
            List::Reading(_) => return self.draw_words(c, t, t.one_moment),
            List::Read(Err(FileError::NoCard)) => return self.draw_words(c, t, t.no_card),
            List::Read(Err(_)) => return self.draw_words(c, t, t.card_fails),
            List::Read(Ok(items)) => items,
        };
        let Some(item) = items.get(self.at) else {
            let words = match self.kind {
                Kind::Photos => t.no_photos,
                Kind::Videos => t.no_videos,
                Kind::Favourites => t.no_favourites,
            };
            return self.draw_words(c, t, words);
        };
        if self.load == Load::Broken {
            c.picture(self.look.picture, PictureSize::Large, W / 2, 100, GREY);
            c.centred(&art::TEXT, W / 2, 146, t.unreadable, GREY);
        }
        if let Some(yes) = self.asks {
            c.shade(Area::new(0, 0, W, H));
            c.picture(Picture::Bin, PictureSize::Large, W / 2, 62, RED);
            let question = if self.kind == Kind::Videos {
                t.ask_video
            } else {
                t.ask_photo
            };
            return draw_question(c, t, question, yes);
        }
        if !self.info {
            return;
        }
        c.shade(Area::new(0, 0, W, BAR + 2));
        c.shade(Area::new(0, H - 28, W, 28));
        let row = H - 14;
        let mut left = 10;
        if self.kind == Kind::Videos {
            if self.load == Load::Shown {
                c.round(Area::new(W / 2 - 34, H / 2 - 34, 68, 68), 34, BLACK);
                c.picture(Picture::Play, PictureSize::Large, W / 2 + 3, H / 2, ORANGE);
                let length = minutes_seconds(self.length);
                left = c.text(&art::TEXT, left, row - art::TEXT.height / 2, &length, WHITE);
            }
        } else {
            let colour = if self.has_star() { YELLOW } else { GREY };
            c.picture(Picture::Star, PictureSize::Small, left + 9, row, colour);
            left += 18;
        }
        let place = format!("{}/{}", self.at + 1, items.len());
        let right = W - 10 - art::TEXT.width(&place);
        c.text(&art::TEXT, right, row - art::TEXT.height / 2, &place, WHITE);
        let title = item
            .name
            .rsplit_once('.')
            .map_or(item.name.as_str(), |n| n.0)
            .to_string();
        // In the middle of the screen, if what is beside it leaves the room
        let beside = left.max(W - right) + 8;
        let title = art::TEXT.fitted(&title, W - 2 * beside);
        c.centred(&art::TEXT, W / 2, row, &title, WHITE);
    }

    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        self.touched = cx.now;
        if let Input::Press(_) = input {
            // It only ends the slide show
            self.deaf = self.show.take().is_some();
            self.info = true;
        }
        if self.deaf || self.items().is_empty() {
            return Action::Draw;
        }
        if let Some(yes) = self.asks {
            match input {
                Input::Press(Key::Left | Key::Right) => self.asks = Some(!yes),
                Input::Press(Key::Ok) => {
                    self.asks = None;
                    self.deaf = true;
                    if yes {
                        return self.delete(cx);
                    }
                }
                _ => {}
            }
            return Action::Draw;
        }
        match input {
            Input::Press(Key::Left) | Input::Repeat(Key::Left) => self.go(-1),
            Input::Press(Key::Right) | Input::Repeat(Key::Right) => self.go(1),
            // Not when it goes down: held, it asks whether to delete
            Input::Click(Key::Ok) => match self.kind {
                Kind::Videos if self.load == Load::Broken => return Action::Say(|t| t.not_played),
                Kind::Videos => return Action::Open(Box::new(Player::new(self.items()[self.at].path()))),
                _ => return self.toggle_star(cx),
            },
            Input::Hold(Key::Ok) => self.asks = Some(false),
            Input::Press(Key::Shutter) if self.kind != Kind::Videos && self.items().len() > 1 => {
                self.show = Some((cx.now + SHOW_EACH, true));
                self.info = false;
            }
            _ => return Action::None,
        }
        Action::Draw
    }

    fn tick(&mut self, cx: &mut Context) -> Action {
        match &mut self.list {
            List::Reading(shown @ false) => {
                *shown = true;
                return Action::Draw;
            }
            List::Reading(_) => {
                self.card = cx.card;
                let list = self.read_list(cx);
                // The newest first; the favourites from the start
                let last = list.as_ref().map_or(0, |l| l.len().saturating_sub(1));
                self.at = if self.kind == Kind::Favourites { 0 } else { last };
                self.list = List::Read(list);
                self.load = Load::Due(true);
                self.picture = Vec::new();
                self.touched = cx.now;
                return Action::None;
            }
            // Another card, or none
            List::Read(_) if self.card != cx.card => {
                self.list = List::Reading(false);
                (self.show, self.asks) = (None, None);
                return Action::Draw;
            }
            List::Read(_) => {}
        }
        if self.items().is_empty() {
            return match core::mem::replace(&mut self.load, Load::Shown) {
                Load::Due(_) => Action::Draw,
                _ => Action::None,
            };
        }
        match self.load {
            Load::Due(false) => {
                self.load = Load::Due(true);
                return Action::Draw;
            }
            Load::Due(true) => {
                self.load = match self.read_picture(cx) {
                    Ok(()) => Load::Shown,
                    Err(_) => Load::Broken,
                };
                if let Some((next, _)) = &mut self.show {
                    // One that cannot be shown is passed over: the picture before it stays
                    let broken = self.load == Load::Broken;
                    *next = cx.board.now() + if broken { PASS_OVER } else { SHOW_EACH };
                    if broken {
                        return Action::None;
                    }
                }
                return Action::Draw;
            }
            _ => {}
        }
        if let Some((next, _)) = self.show {
            if cx.now >= next {
                self.at = round_trip(self.at, 1, self.items().len());
                self.load = Load::Due(true);
            }
            return Action::None;
        }
        let quiet = cx.now - self.touched;
        if quiet >= SHOW_AFTER && self.kind != Kind::Videos && self.asks.is_none() && self.items().len() > 1 {
            self.show = Some((cx.now, false));
            self.info = false;
            return Action::Draw;
        }
        let info = quiet < INFO || self.kind == Kind::Videos || self.load == Load::Broken;
        if core::mem::replace(&mut self.info, info) != info {
            return Action::Draw;
        }
        Action::None
    }
    fn hides_bar(&self) -> bool {
        !self.info && self.asks.is_none() && !self.items().is_empty()
    }
    /// A slide show that began by itself does not empty the battery.
    fn keeps_awake(&self) -> bool {
        matches!(self.show, Some((_, true)))
    }
}
