//! The whole firmware on a camera that is only memory.
use super::*;
use crate::board::{AppFile, FileError, Files, Lens, Reading, Recorder, Speaker};
use crate::photo::{Effect, Size};
use crate::settings::Item;
use crate::update;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use h92::clock::DateTime;
use h92::keys::Event;
use h92::screen::{Frame, HEIGHT, WIDTH};
use versions::chip::{file, seal, some, Chip};
use versions::{Broken, Flash, Part};
use Key::{Left, Power, Projector, Right};

struct Memory {
    files: BTreeMap<String, Vec<u8>>,
    card: bool,
    full: bool,
    free: u64,
    deleted: Vec<String>,
}
impl Files for Memory {
    fn read(&mut self, path: &str) -> Result<Vec<u8>, FileError> {
        if !self.card {
            return Err(FileError::NoCard);
        }
        self.files.get(path).cloned().ok_or(FileError::NotFound)
    }
    fn open(&mut self, path: &str) -> Result<Box<dyn Reading>, FileError> {
        Ok(Box::new(crate::film::tests::Memory(self.read(path)?)))
    }
    fn write(&mut self, path: &str, content: &[u8]) -> Result<(), FileError> {
        if !self.card {
            return Err(FileError::NoCard);
        }
        self.files.insert(path.to_string(), content.to_vec());
        Ok(())
    }
    fn add(&mut self, path: &str, content: &[u8]) -> Result<(), FileError> {
        if self.files.contains_key(path) {
            return Err(FileError::Exists);
        }
        if self.full {
            return Err(FileError::Full);
        }
        self.write(path, content)
    }
    fn delete(&mut self, path: &str) -> Result<(), FileError> {
        self.deleted.push(path.to_string());
        self.files.remove(path).map(|_| ()).ok_or(FileError::NotFound)?;
        self.free += 100 << 20;
        Ok(())
    }
    fn free(&mut self) -> Result<u64, FileError> {
        self.card.then_some(self.free).ok_or(FileError::NoCard)
    }
    fn list(&mut self, folder: &str) -> Result<Vec<String>, FileError> {
        let names = self
            .files
            .keys()
            .filter_map(|p| p.strip_prefix(folder)?.strip_prefix('/'));
        let names: Vec<_> = names.map(|n| n.to_string()).collect();
        match (self.card, names.is_empty()) {
            (false, _) => Err(FileError::NoCard),
            (_, true) => Err(FileError::NotFound),
            _ => Ok(names),
        }
    }
    fn format(&mut self) -> Result<(), FileError> {
        if !self.card {
            return Err(FileError::NoCard);
        }
        if self.full {
            return Err(FileError::Failed);
        }
        self.files.clear();
        Ok(())
    }
    fn present(&mut self) -> bool {
        self.card
    }
    fn apps(&mut self) -> Result<Vec<AppFile>, FileError> {
        let app = |(path, d): (&String, &Vec<u8>)| AppFile {
            path: path.clone(),
            title: path.clone(),
            icon: None,
            works: !d.is_empty(),
        };
        match self.card {
            true => Ok(self
                .files
                .iter()
                .filter(|f| f.0.starts_with("APPS/"))
                .map(app)
                .collect()),
            false => Err(FileError::NoCard),
        }
    }
}

#[derive(Default)]
struct Eye {
    on: bool,
    size: Size,
    broken: bool,
    live: u32,
    last: Option<(usize, Effect)>,
    /// The first bytes of the files shown
    seen: Vec<u8>,
    shots: u8,
}
impl Lens for Eye {
    fn open(&mut self, size: Size) -> bool {
        self.size = size;
        self.on = !self.broken;
        self.on
    }
    fn close(&mut self) {
        self.on = false;
    }
    fn live(&mut self, zoom: usize, effect: Effect) -> bool {
        assert!(self.on);
        self.live += 1;
        self.last = Some((zoom, effect));
        !self.broken
    }
    fn shoot(&mut self, _: usize, _: Effect) -> Option<Vec<u8>> {
        self.shots += 1;
        (!self.broken).then(|| vec![self.shots])
    }
    fn view(&mut self, file: &[u8]) -> bool {
        self.seen.extend(file.first());
        !file.is_empty()
    }
}

/// Plays as time goes on: [`Fake::now`] tells it
#[derive(Default)]
struct Loud {
    rate: u32,
    waiting: usize,
    heard: Vec<i16>,
    opened: u32,
}
impl Speaker for Loud {
    fn open(&mut self, rate: u32) {
        self.close();
        self.rate = rate;
        self.opened += 1;
    }
    fn room(&self) -> usize {
        self.rate as usize / 2 - self.waiting
    }
    fn write(&mut self, samples: &[i16]) {
        assert!(samples.len() <= self.room());
        self.waiting += samples.len();
        self.heard.extend(samples);
    }
    fn waiting(&self) -> usize {
        self.waiting
    }
    fn close(&mut self) {
        self.heard.truncate(self.heard.len() - self.waiting);
        (self.rate, self.waiting) = (0, 0);
    }
}

struct Fake {
    /// While it films, and when it ends
    film_fails: (bool, bool),
    now: Micros,
    event: Option<Event>,
    raw: u16,
    cable: Cable,
    frame: Box<Frame>,
    pictures: u32,
    light: bool,
    projector: bool,
    tones: Vec<u32>,
    volume: u8,
    files: Memory,
    eye: Eye,
    loud: Loud,
    film: Option<(String, Micros)>,
    started: Option<(String, u32)>,
    returned: Option<u32>,
    date: Option<DateTime>,
    armed: Option<DateTime>,
    lent: u32,
    repaired: u32,
    chip: Chip,
}
impl Board for Fake {
    fn now(&self) -> Micros {
        self.now
    }
    fn key(&mut self) -> Option<Event> {
        self.event.take()
    }
    fn battery(&self) -> u16 {
        self.raw
    }
    fn cable(&self) -> Cable {
        self.cable
    }
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
    fn show(&mut self) {
        self.pictures += 1;
    }
    fn set_light(&mut self, on: bool) {
        self.light = on;
    }
    fn set_projector(&mut self, on: bool) {
        self.projector = on;
    }
    fn projector(&self) -> bool {
        self.projector
    }
    fn tone(&mut self, hz: u32, _: u32) {
        self.tones.push(hz);
    }
    fn set_volume(&mut self, volume: u8) {
        self.volume = volume;
    }
    fn files(&mut self) -> &mut dyn Files {
        &mut self.files
    }
    fn lens(&mut self) -> &mut dyn Lens {
        &mut self.eye
    }
    fn recorder(&mut self) -> &mut dyn Recorder {
        self
    }
    fn speaker(&mut self) -> &mut dyn Speaker {
        &mut self.loud
    }
    fn flash(&mut self) -> &mut dyn Flash {
        &mut self.chip
    }
    fn start_app(&mut self, path: &str, state: u32) {
        self.started = Some((path.to_string(), state));
    }
    fn returned(&self) -> Option<u32> {
        self.returned
    }
    fn date(&mut self) -> Option<DateTime> {
        self.date
    }
    fn set_date(&mut self, date: DateTime) -> bool {
        self.date = Some(date);
        true
    }
    fn repair(&mut self) {
        self.repaired += 1;
    }
    fn arm(&mut self, at: Option<DateTime>) {
        self.armed = at;
    }
    fn armed(&mut self) -> Option<DateTime> {
        self.armed
    }
    fn lend_card(&mut self, _: Watch, _: u8) -> bool {
        self.lent += 1;
        self.lent == 1
    }
}

/// A picture each turn, 10 ms; each second takes 1 MiB
impl Recorder for Fake {
    fn start(&mut self, path: &str) -> Result<(), FileError> {
        assert!(self.eye.on && self.film.is_none());
        self.files.add(path, b"film")?;
        self.film = Some((path.to_string(), self.now));
        Ok(())
    }
    fn roll(&mut self) -> Result<u32, FileError> {
        let (_, since) = self.film.as_ref().unwrap();
        self.files.free -= (1 << 20) / 100;
        if self.film_fails.0 {
            return Err(FileError::Failed);
        }
        Ok((self.now - *since).as_millis() as u32)
    }
    fn stop(&mut self) -> Result<(), FileError> {
        let (path, since) = self.film.take().unwrap();
        if self.film_fails.1 {
            return Err(FileError::Failed);
        }
        let length = (self.now - since).as_millis();
        self.files.write(&path, format!("{length} ms").as_bytes())
    }
}

struct Test {
    app: App,
    b: Fake,
    ticks: bool,
}
impl Test {
    fn with(cable: Cable, card: bool, files: BTreeMap<String, Vec<u8>>) -> Test {
        let mut b = Fake {
            now: Micros::from_millis(500),
            event: None,
            raw: 510,
            cable,
            frame: Box::new(Frame([0; WIDTH * HEIGHT])),
            pictures: 0,
            light: true,
            film_fails: (false, false),
            projector: true,
            tones: vec![],
            volume: 99,
            files: Memory {
                files,
                card,
                full: false,
                free: 1 << 30,
                deleted: vec![],
            },
            eye: Eye::default(),
            loud: Loud::default(),
            film: None,
            started: None,
            returned: None,
            date: None,
            armed: None,
            lent: 0,
            repaired: 0,
            chip: Chip::blank(),
        };
        let app = App::new(&mut b);
        Test { app, b, ticks: false }
    }
    /// With our own firmware in the flash
    fn ours(files: BTreeMap<String, Vec<u8>>) -> Test {
        let mut t = Test::with(Cable::None, true, files);
        t.b.chip.lay_out();
        t.b.chip.put(Part::First, 2, &some(1));
        t.b.chip.put(Part::Second, 1, &some(1));
        t.b.chip.running = Some(some(1));
        t
    }
    fn new() -> Test {
        Test::with(Cable::None, true, BTreeMap::new())
    }
    fn run(&mut self, ms: u64) -> State {
        for _ in 0..ms / 10 {
            self.b.now = self.b.now + Micros::from_millis(10);
            // Its clock stands still, but for the tests of the alarm
            if self.ticks && self.b.now.as_millis() % 1000 == 0 {
                self.b.date = self.b.date.map(|d| DateTime::from_seconds(d.seconds() + 1));
            }
            self.b.loud.waiting = self.b.loud.waiting.saturating_sub(self.b.loud.rate as usize / 100);
            if self.app.step(&mut self.b) == State::Off {
                return State::Off;
            }
        }
        State::Running
    }
    fn hold(&mut self, key: Key, ms: u64) -> State {
        self.b.event = Some(Event::Pressed(key));
        if self.run(ms) == State::Off {
            return State::Off;
        }
        self.b.event = Some(Event::Released(key, Micros::from_millis(ms)));
        self.run(50)
    }
    fn press(&mut self, keys: &[Key]) {
        for key in keys {
            assert_eq!(self.hold(*key, 100), State::Running);
        }
    }
    fn depth(&self) -> usize {
        self.app.screens.len()
    }
    fn get(&self, item: Item) -> u8 {
        self.app.settings.get(item)
    }
}
const TO_SETTINGS: [Key; 3] = [Left, Left, Key::Ok];

#[test]
fn starts_in_the_home_menu_with_the_projector_off() {
    let mut t = Test::new();
    t.run(500);
    assert!(!t.b.projector && t.depth() == 1 && t.b.pictures > 0);
    let drawn = t.b.pictures;
    t.run(5000);
    assert_eq!(t.b.pictures, drawn, "it draws though nothing changes");
}
#[test]
fn settings_are_kept_in_the_flash() {
    let mut t = Test::ours(BTreeMap::new());
    t.press(&TO_SETTINGS);
    t.press(&[Right, Key::Ok, Right, Key::Ok]);
    t.press(&[Left, Key::Ok, Right, Right, Power]);
    // Written once, when the user leaves the settings
    assert_eq!((t.depth(), t.b.chip.operations), (2, 0));
    t.press(&[Power]);
    assert_eq!((t.depth(), t.b.chip.operations, says(&t)), (1, 2, None));
    t.press(&TO_SETTINGS);
    t.press(&[Key::Ok, Right, Left, Key::Ok, Power]);
    assert_eq!(t.b.chip.operations, 2, "nothing has changed");
    let again = |b: Fake| Test {
        app: App::new(&mut { b }),
        ..Test::new()
    };
    let t = again(t.b);
    assert_eq!((t.get(Item::PhotoSize), t.get(Item::Volume)), (1, 7));
}
#[test]
fn settings_are_kept_when_the_camera_goes_off() {
    let mut t = Test::ours(BTreeMap::new());
    t.press(&TO_SETTINGS);
    t.press(&[Key::Ok, Right]);
    assert_eq!(t.hold(Power, 1500), State::Off);
    assert_eq!(store::load(&t.b.chip).get(Item::Volume), 6);
}
/// As when our firmware is tried from RAM, on a camera with the stock firmware: the settings hold, and the flash is not touched.
#[test]
fn a_flash_that_is_not_ours_is_never_written() {
    let mut t = Test::new();
    let before = t.b.chip.data.clone();
    t.press(&TO_SETTINGS);
    t.press(&[Key::Ok, Right, Power, Power]);
    assert_eq!(says(&t), Some(t.app.settings.texts().not_saved));
    assert_eq!(t.get(Item::Volume), 6);
    t.run(2500);
    // It says so once
    t.press(&[Key::Ok, Power]);
    assert_eq!((says(&t), t.get(Item::Volume)), (None, 6));
    t.press(&TO_SETTINGS);
    t.press(&[Key::Ok, Right]);
    assert_eq!(t.hold(Power, 1500), State::Off);
    assert!(t.b.chip.operations == 0 && t.b.chip.data == before);
}
#[test]
fn defaults_ask_first() {
    let mut t = Test::new();
    t.app.settings.set(Item::PhotoSize, 1);
    t.app.settings.set(Item::Language, 1);
    t.press(&TO_SETTINGS);
    t.press(&[Left, Left, Key::Ok, Key::Ok]);
    assert_eq!(t.get(Item::PhotoSize), 1);
    t.press(&[Key::Ok, Left, Key::Ok]);
    assert_eq!((t.get(Item::PhotoSize), t.get(Item::Language)), (0, 1));
}
/// Settings, then to the question
const TO_FORMAT: [Key; 7] = [Left, Left, Key::Ok, Left, Left, Left, Key::Ok];
fn with_a_photo() -> Test {
    let mut t = Test::with(Cable::None, true, [("PHOTO/PHO00000.JPG".to_string(), vec![1])].into());
    t.app.settings.set(Item::Volume, 3);
    t.press(&TO_FORMAT);
    assert_eq!(t.depth(), 3);
    t
}
#[test]
fn formatting_asks_and_begins_on_no() {
    let photo = |t: &Test| t.b.files.files.contains_key("PHOTO/PHO00000.JPG");
    let mut t = with_a_photo();
    t.press(&[Key::Ok]);
    assert_eq!((t.depth(), photo(&t)), (2, true));
    // Not by the keys beside, nor by going back
    t.press(&[Key::Ok, Left, Key::Shutter, Projector, Power]);
    assert_eq!((t.depth(), photo(&t)), (2, true));
    t.press(&[Key::Ok, Left, Right, Key::Ok]);
    assert_eq!((t.depth(), photo(&t)), (2, true));
    // Another card: the answer was not for it
    t.press(&[Key::Ok, Left]);
    t.b.files.card = false;
    t.run(1500);
    assert_eq!(t.depth(), 2);
    t.b.files.card = true;
    t.run(1500);
    assert!(photo(&t));
    // Yes: nothing is on it then
    t.press(&[Key::Ok, Left, Key::Ok]);
    t.run(100);
    let words = t.app.words.map(|w| w.0);
    assert_eq!((t.depth(), words), (2, Some(Settings::default().texts().done)));
    assert!(t.b.files.files.is_empty());
}
#[test]
fn formatting_that_fails() {
    let mut t = with_a_photo();
    t.b.files.full = true;
    t.press(&[Left, Key::Ok]);
    t.run(100);
    let texts = Settings::default().texts();
    assert_eq!((t.depth(), t.app.words.map(|w| w.0)), (2, Some(texts.format_fails)));
    t.b.files.card = false;
    t.press(&[Key::Ok, Left, Key::Ok]);
    t.run(100);
    assert_eq!((t.depth(), t.app.words.map(|w| w.0)), (2, Some(texts.no_card)));
}
#[test]
fn the_projector_key() {
    let mut t = Test::new();
    t.hold(Projector, 300);
    assert!(!t.b.projector);
    t.hold(Projector, 1000);
    assert!(t.b.projector);
    t.hold(Projector, 1000);
    assert!(!t.b.projector);
    t.b.cable = Cable::In;
    t.hold(Projector, 1000);
    assert!(t.b.projector);
    t.b.cable = Cable::None;
    t.run(20);
    t.b.cable = Cable::In;
    t.run(20);
    assert!(t.b.projector);
}
#[test]
fn the_projector_in_camera_and_video() {
    for way in [&[Key::Ok][..], &[Right, Key::Ok]] {
        let mut t = Test::new();
        t.hold(Projector, 1000);
        t.press(way);
        t.run(100);
        assert!(t.b.projector && t.depth() == 2);
        t.hold(Projector, 1000);
        assert!(!t.b.projector);
        t.hold(Projector, 1000);
        assert!(t.b.projector && t.depth() == 2);
    }
}
#[test]
fn switches_off_with_the_projector_off() {
    let mut t = Test::new();
    t.hold(Projector, 1000);
    assert!(t.b.projector);
    assert_eq!(t.hold(Power, 1100), State::Off);
    assert!(!t.b.projector);
}
#[test]
fn time_outs() {
    let mut t = Test::new();
    t.hold(Projector, 1000);
    t.run(119_000);
    assert!(t.b.light);
    t.run(2000);
    assert!(!t.b.light && t.b.projector);
    // The first key only lights the screen
    t.press(&[Key::Ok]);
    assert!(t.b.light && t.depth() == 1);
    t.press(&[Key::Ok]);
    assert_eq!(t.depth(), 2);
    assert_eq!(t.run(310_000), State::Off);
    assert!(!t.b.projector);
}
#[test]
fn in_the_dark_the_long_presses_work_at_once() {
    let mut t = Test::new();
    t.hold(Projector, 1000);
    t.run(121_000);
    t.hold(Projector, 1000);
    assert!(t.b.light && !t.b.projector);
    t.run(181_000);
    assert!(!t.b.light);
    assert_eq!(t.hold(Power, 1100), State::Off);
}
#[test]
fn an_empty_battery_but_not_on_a_cable() {
    let mut t = Test::new();
    t.run(100);
    t.b.raw = 400;
    assert_eq!(t.run(2000), State::Running);
    assert_eq!(t.run(2000), State::Off);
    let mut t = Test::new();
    t.b.cable = Cable::In;
    t.b.raw = 400;
    assert_eq!(t.run(5000), State::Running);
}
#[test]
fn a_cable_at_the_start() {
    let mut t = Test::with(Cable::In, true, BTreeMap::new());
    t.run(4000);
    assert_eq!(t.depth(), 1);
}
#[test]
fn a_key_clicks_at_the_volume_chosen() {
    let mut t = Test::new();
    assert_eq!(t.b.volume, 5);
    t.press(&TO_SETTINGS);
    t.press(&[Key::Ok, Left, Left]);
    assert_eq!((t.b.volume, t.b.tones.len()), (3, 6));
}
#[test]
fn a_count_down_rings_and_keeps_the_camera_on() {
    let mut t = Test::new();
    // Tools, count down, 3 minutes and a half
    t.press(&[Left, Left, Left, Key::Ok, Right, Right, Key::Ok, Right]);
    t.press(&[Projector; 6]);
    t.press(&[Key::Ok]);
    t.b.tones.clear();
    assert_eq!(t.run(209_000), State::Running);
    assert!(t.b.tones.is_empty() && t.b.light);
    t.run(3000);
    assert!(t.b.tones.len() > 4, "{:?}", t.b.tones);
    // A key stops it, and nothing else
    t.press(&[Key::Ok]);
    t.b.tones.clear();
    t.run(3000);
    assert!(t.b.tones.is_empty() && t.depth() == 3);
    assert_eq!(t.run(310_000), State::Off);
}
#[test]
fn apps() {
    let files = [("APPS/a", 1), ("APPS/b", 0), ("APPS/c", 1)];
    let files = files.map(|(name, size)| (name.to_string(), vec![0; size]));
    let mut t = Test::with(Cable::None, true, files.into());
    t.press(&[Left, Left, Left, Left, Key::Ok]);
    t.run(100);
    t.press(&[Right, Key::Ok]);
    assert!(t.b.started.is_none() && t.app.words.is_some(), "one that cannot start");
    t.press(&[Right, Key::Ok]);
    t.run(100);
    assert_eq!(t.b.started.take(), Some(("APPS/c".to_string(), 2)));
    // When it ends, the list is there again, with that app chosen
    t.b.returned = Some(2);
    t.b.cable = Cable::In;
    t.app = App::new(&mut t.b);
    t.run(100);
    assert_eq!(t.depth(), 2);
    t.press(&[Key::Ok]);
    t.run(100);
    assert_eq!(t.b.started.take(), Some(("APPS/c".to_string(), 2)));
    // The card goes
    t.b.files.card = false;
    t.run(1500);
    t.press(&[Key::Ok]);
    t.run(100);
    assert!(t.b.started.is_none() && t.app.no_card);
}
#[test]
fn a_card_put_in_later() {
    let mut t = Test::with(Cable::None, false, BTreeMap::new());
    t.run(1500);
    assert!(t.app.no_card);
    t.b.files.card = true;
    t.run(1500);
    assert!(!t.app.no_card);
}
#[test]
fn the_date() {
    let mut t = Test::new();
    t.b.date = DateTime::new(2028, 2, 1, 9, 5, 0);
    t.press(&TO_SETTINGS);
    // The 31st of February is refused, the 29th is there in 2028
    t.press(&[Left, Left, Left, Left, Left, Key::Ok, Key::Shutter, Key::Ok]);
    assert!(t.depth() == 3 && t.app.words.is_some());
    t.press(&[Key::Shutter, Key::Shutter, Right, Right, Right, Projector, Key::Ok]);
    assert_eq!((t.depth(), t.b.date), (2, DateTime::new(2028, 2, 29, 10, 5, 0)));
}
#[test]
fn the_card_is_lent_once() {
    let mut t = Test::new();
    t.press(&[Left, Key::Ok]);
    t.run(100);
    assert_eq!((t.b.lent, t.depth()), (1, 1));
    t.press(&[Key::Ok]);
    t.run(1000);
    assert_eq!((t.b.lent, t.depth()), (2, 2));
}

const PHOTO: [Key; 1] = [Key::Shutter];
fn camera(files: &[&str]) -> Test {
    let files = files.iter().map(|n| (format!("PHOTO/{n}"), vec![99])).collect();
    let mut t = Test::with(Cable::None, true, files);
    t.press(&PHOTO);
    t.run(100);
    assert!(t.b.eye.on && t.depth() == 2 && !t.b.projector);
    t
}
fn photos(t: &Test) -> Vec<(&str, &[u8])> {
    let new = t.b.files.files.iter().filter(|(_, d)| **d != [99]);
    new.map(|(n, d)| (n.as_str(), d.as_slice())).collect()
}
#[test]
fn photos_go_to_the_card_after_the_last() {
    let mut t = camera(&["PHO00007.JPG", "holiday.jpg"]);
    t.press(&PHOTO);
    t.press(&PHOTO);
    assert_eq!(
        photos(&t),
        [("PHOTO/PHO00008.JPG", &[1][..]), ("PHOTO/PHO00009.JPG", &[2])]
    );
    // The photo stays for a while, then the live picture goes on
    let live = t.b.eye.live;
    t.run(500);
    assert_eq!(t.b.eye.live, live);
    t.run(1500);
    assert!(t.b.eye.live > live);
    t.press(&[Power]);
    assert!(!t.b.eye.on && t.depth() == 1);
}
#[test]
fn the_sizes_chosen_are_used() {
    let mut t = Test::with(Cable::None, true, BTreeMap::new());
    t.app.settings.set(Item::VideoSize, 1);
    t.press(&[Key::Ok]);
    t.run(100);
    assert_eq!((t.b.eye.on, t.b.eye.size), (true, Size::Middle));
    t.press(&[Power, Right, Key::Ok]);
    t.run(100);
    assert_eq!((t.b.eye.on, t.b.eye.size), (true, Size::Whole));
}
#[test]
fn bursts_and_the_timer() {
    let mut t = camera(&[]);
    t.press(&[Key::Ok, Key::Shutter]);
    t.run(2000);
    // Another key stops it
    t.press(&[Left]);
    t.run(5000);
    assert_eq!((photos(&t).len(), t.b.eye.last), (0, Some((0, Effect::None))));
    t.press(&PHOTO);
    t.run(2500);
    assert_eq!(photos(&t).len(), 0);
    t.run(700);
    assert_eq!(photos(&t).len(), 1);
    t.press(&[Key::Ok, Key::Ok, Key::Ok, Key::Ok, Key::Shutter]);
    t.run(200);
    assert_eq!(photos(&t).len(), 6);
}
#[test]
fn zoom_and_effects() {
    let mut t = camera(&[]);
    t.press(&[Right, Right]);
    assert_eq!(t.b.eye.last, Some((0, Effect::Sepia)));
    t.hold(Right, 600);
    assert_eq!(t.b.eye.last, Some((1, Effect::Sepia)));
    t.hold(Right, 3000);
    assert_eq!(t.b.eye.last, Some((3, Effect::Sepia)));
    t.hold(Left, 3000);
    t.press(&[Left, Left, Left]);
    assert_eq!(t.b.eye.last, Some((0, Effect::Cold)));
}
#[test]
fn a_photo_that_cannot_be_kept_says_so() {
    let mut t = camera(&[]);
    let words = |t: &Test| t.app.words.map(|w| w.0);
    let texts = Settings::default().texts();
    t.b.files.full = true;
    t.press(&PHOTO);
    assert_eq!(words(&t), Some(texts.card_full));
    t.b.files.card = false;
    t.press(&PHOTO);
    assert_eq!((words(&t), t.b.eye.shots), (Some(texts.no_card), 1));
    t.b.eye.broken = true;
    t.run(100);
    assert_eq!((words(&t), t.depth()), (Some(texts.lens_fails), 1));
}
#[test]
fn a_file_that_appears_is_not_written_over() {
    let mut t = camera(&[]);
    t.press(&PHOTO);
    t.b.files.files.insert("PHOTO/PHO00001.JPG".into(), vec![99]);
    t.press(&PHOTO);
    assert_eq!(photos(&t).last().unwrap().0, "PHOTO/PHO00002.JPG");
}

fn video(loops: u8) -> Test {
    let mut t = Test::new();
    t.app.settings.set(Item::Loop, loops);
    t.app.saved = t.app.settings;
    t.press(&[Right, Key::Ok]);
    t.run(100);
    assert!(t.b.eye.on && t.depth() == 2);
    t
}
fn videos(t: &Test) -> Vec<(&str, u32)> {
    let ms = |d: &Vec<u8>| {
        let text = core::str::from_utf8(d).unwrap();
        text.trim_end_matches(" ms").parse().unwrap_or(0)
    };
    let all = t.b.files.files.iter().filter(|(n, _)| n.starts_with("VIDEO/"));
    all.map(|(n, d)| (n.as_str(), ms(d))).collect()
}
#[test]
fn a_video_starts_and_stops_with_the_same_key() {
    let mut t = video(0);
    t.press(&PHOTO);
    // Longer than the time-outs
    t.run(6 * 60_000);
    assert!(t.b.light && t.b.film.is_some());
    t.press(&[Key::Ok]);
    let all = videos(&t);
    assert!(all.len() == 1 && all[0].0 == "VIDEO/MOV00000.AVI" && all[0].1.abs_diff(360_100) < 200);
    t.press(&PHOTO);
    t.run(1000);
    // Going back ends it too, and so does switching off
    t.press(&[Power]);
    assert!(t.b.film.is_none() && !t.b.eye.on && videos(&t)[1].1 > 900);
    t.press(&[Key::Ok]);
    t.run(100);
    t.press(&PHOTO);
    assert_eq!(t.hold(Power, 1100), State::Off);
    assert!(t.b.film.is_none() && !t.b.eye.on && videos(&t)[2].1 > 900);
}
#[test]
fn a_long_video_goes_on_in_the_next_file() {
    let mut t = video(0);
    t.press(&PHOTO);
    t.run(11 * 60_000);
    t.press(&PHOTO);
    let lengths: Vec<u32> = videos(&t).iter().map(|v| v.1 / 60_000).collect();
    assert_eq!((lengths, t.b.files.deleted.len()), (vec![10, 1], 0));
}
#[test]
fn a_full_card_ends_a_video_and_keeps_it() {
    let mut t = video(0);
    t.b.files.free = 26 << 20;
    t.press(&PHOTO);
    t.run(30_000);
    assert!(t.b.film.is_none() && (15_000..25_000).contains(&videos(&t)[0].1));
    t.press(&PHOTO);
    let words = t.app.words.map(|w| w.0);
    assert_eq!(
        (words, videos(&t).len()),
        (Some(Settings::default().texts().card_full), 1)
    );
}
#[test]
fn a_video_that_breaks_off_is_not_one_that_is_lost() {
    let texts = Settings::default().texts();
    for (fails, says, kept) in [
        ((true, false), texts.video_fails, 1),
        ((true, true), texts.video_lost, 0),
        ((false, true), texts.video_lost, 0),
    ] {
        let mut t = video(0);
        t.press(&PHOTO);
        t.run(1000);
        t.b.film_fails = fails;
        t.run(20);
        if !fails.0 {
            t.press(&PHOTO);
        }
        let long = videos(&t).iter().filter(|v| v.1 > 900).count();
        assert_eq!((t.app.words.map(|w| w.0), long), (Some(says), kept));
    }
}
/// 3 minutes a piece, 180 MiB; room for three: it deletes its own pieces, and not what was there.
#[test]
fn a_loop_replaces_its_oldest_pieces() {
    let mut t = video(1);
    t.b.files.files.insert("VIDEO/MOV00004.AVI".into(), b"7 ms".to_vec());
    t.b.files.free = 600 << 20;
    t.press(&PHOTO);
    t.run(14 * 60_000);
    assert!(t.b.film.is_some());
    assert_eq!(t.b.files.deleted[..2], ["VIDEO/MOV00005.AVI", "VIDEO/MOV00006.AVI"]);
    t.press(&PHOTO);
    assert_eq!(videos(&t)[0], ("VIDEO/MOV00004.AVI", 7));
}

const TO_ALBUM: [Key; 3] = [Right, Right, Key::Ok];
/// Photos 0 to `n` - 1, whose content is their number and one
fn album(n: u8, more: &[(&str, &[u8])]) -> Test {
    let photo = |i: u8| (format!("PHOTO/PHO{i:05}.JPG"), vec![i + 1]);
    let more = more.iter().map(|(n, d)| (n.to_string(), d.to_vec()));
    let mut t = Test::with(Cable::None, true, (0..n).map(photo).chain(more).collect());
    t.press(&TO_ALBUM);
    t
}
fn seen(t: &mut Test) -> Vec<u8> {
    core::mem::take(&mut t.b.eye.seen)
}
const FAVOURITES: &str = "SYSTEM/forva.bat";

#[test]
fn photos_one_after_the_other_from_the_newest() {
    let mut t = album(
        3,
        &[
            ("PHOTO/._PHO00001.JPG", b"x"),
            ("PHOTO/notes.txt", b"y"),
            ("PHOTO/at sea.jpeg", b"z"),
        ],
    );
    t.press(&[Key::Ok]);
    assert_eq!((seen(&mut t), t.depth()), (vec![b'z'], 3));
    t.press(&[Left, Left, Left, Left, Right]);
    assert_eq!(seen(&mut t), [3, 2, 1, b'z', 1]);
    // The words go after a while, and that reads nothing again
    assert!(!t.app.screens[2].hides_bar());
    t.run(4000);
    assert!(t.app.screens[2].hides_bar() && seen(&mut t).is_empty());
    t.press(&[Power]);
    assert!(t.depth() == 2 && !t.b.files.files.contains_key(FAVOURITES));
}
#[test]
fn nothing_to_show() {
    let mut t = album(0, &[]);
    for _ in 0..3 {
        t.press(&[Key::Ok, Key::Ok, Left, Key::Shutter]);
        t.hold(Key::Ok, 1200);
        t.run(30_000);
        assert_eq!((t.depth(), t.app.screens[2].hides_bar()), (3, false));
        t.press(&[Power, Right]);
    }
    let mut t = album(2, &[]);
    t.press(&[Key::Ok]);
    // Without its card, and with it again
    t.b.files.card = false;
    t.run(1500);
    t.press(&[Left, Key::Ok]);
    t.b.files.card = true;
    seen(&mut t);
    t.run(1500);
    assert_eq!(seen(&mut t), [2]);
}
#[test]
fn a_star_is_kept_in_the_stock_firmwares_file() {
    let mut t = album(
        3,
        &[
            ("PHOTO/at sea.jpg", b"z"),
            (FAVOURITES, b"S0000001.JPG\0\x80\0\0PHO00077.JPG\0\x80\0\0"),
        ],
    );
    // Not by the key that opens the photos; and not for a name that the stock firmware does not know
    t.press(&[Key::Ok]);
    t.press(&[Key::Ok]);
    assert_eq!(t.b.files.files[FAVOURITES].len(), 32);
    t.press(&[Left, Key::Ok, Left, Left, Key::Ok]);
    let list = t.b.files.files[FAVOURITES].clone();
    assert_eq!((list.len(), &list[32..48]), (64, &b"PHO00002.JPG\0\x80\0\0"[..]));
    t.press(&[Key::Ok]);
    assert_eq!(t.b.files.files[FAVOURITES].len(), 48);
    // The one that is there and has a star
    t.press(&[Power, Left, Key::Ok]);
    seen(&mut t);
    t.press(&[Right]);
    assert_eq!(seen(&mut t), [3]);
}
#[test]
fn deletion_asks_first() {
    let mut t = album(3, &[(FAVOURITES, b"PHO00002.JPG\0\x80\0\0PHO00001.JPG\0\x80\0\0")]);
    t.press(&[Key::Ok]);
    // No is chosen at first
    t.hold(Key::Ok, 1200);
    t.press(&[Key::Ok]);
    assert!(t.b.files.deleted.is_empty());
    // The power key and a card taken out are no answer
    t.hold(Key::Ok, 1200);
    t.press(&[Left, Power, Key::Ok]);
    assert!(t.b.files.deleted.is_empty());
    t.hold(Key::Ok, 1200);
    t.press(&[Left, Key::Ok]);
    assert_eq!(t.b.files.deleted, ["PHOTO/PHO00002.JPG"]);
    // From the favourites too, and the next photo gets no star by the same key
    assert_eq!(t.b.files.files[FAVOURITES], b"PHO00001.JPG\0\x80\0\0");
    assert_eq!(seen(&mut t).last(), Some(&2));
    for _ in 0..2 {
        t.hold(Key::Ok, 1200);
        t.press(&[Right, Key::Ok]);
    }
    assert!(!t.b.files.files.keys().any(|f| f.starts_with("PHOTO/")) && t.b.files.files[FAVOURITES].is_empty());
    t.press(&[Key::Ok, Left]);
}
#[test]
fn the_slide_show() {
    let mut t = album(3, &[]);
    t.press(&[Key::Ok]);
    t.run(19_000);
    assert_eq!(seen(&mut t), [3]);
    t.run(12_000);
    assert_eq!(seen(&mut t), [1, 2, 3]);
    // A key ends it, and does nothing else
    t.press(&[Key::Ok]);
    assert!(seen(&mut t).is_empty() && !t.b.files.files.contains_key(FAVOURITES));
    // The camera goes off as ever, unless a key has started the show
    assert_eq!(t.run(5 * 60_000), State::Off);
    let mut t = album(3, &[]);
    t.press(&[Key::Ok]);
    t.press(&[Key::Shutter]);
    assert_eq!(t.run(10 * 60_000), State::Running);
    assert!(t.b.light && seen(&mut t).len() > 100);
}

fn player(film: Vec<u8>) -> Test {
    let mut t = album(
        1,
        &[("VIDEO/MOV00000.AVI", &film), ("Myvideo/MOV00000.AVI", b"no video")],
    );
    t.press(&[Right, Key::Ok, Left]);
    assert_eq!((seen(&mut t), t.depth()), (vec![0], 3));
    t.press(&[Key::Ok]);
    assert_eq!(t.depth(), 4);
    t
}
#[test]
fn a_video_plays_with_its_sound() {
    let mut t = player(crate::film::tests::a_film(4));
    t.run(2500);
    // It has begun, and every picture came
    let first = seen(&mut t);
    let count = first.len() as u8;
    assert!((48..=54).contains(&count), "{count}");
    assert_eq!(first, (0..count).collect::<Vec<_>>());
    // Pause: silence, and the same picture
    t.press(&[Key::Ok]);
    seen(&mut t);
    t.run(20_000);
    assert!(seen(&mut t).iter().all(|p| p.abs_diff(count) < 4) && t.b.loud.rate == 0);
    // The volume, on the camera's two upper keys
    let volume = t.get(Item::Volume);
    t.press(&[Projector]);
    assert_eq!(t.b.volume, volume + 1);
    t.press(&[Key::Shutter, Key::Shutter]);
    assert_eq!(t.b.volume, volume - 1);
    seen(&mut t);
    t.press(&[Key::Ok]);
    t.run(2000);
    // To the end, then back to the album
    assert_eq!((t.depth(), t.b.loud.rate), (3, 0));
    assert_eq!(*seen(&mut t).last().unwrap(), 79);
    // All sound, each second in its place, but for what the pause cut
    let heard = &t.b.loud.heard;
    assert!(
        heard.len().abs_diff(64_000) < 1000 && heard.is_sorted(),
        "{}",
        heard.len()
    );
}
#[test]
fn jumps_in_a_video() {
    let mut t = player(crate::film::tests::a_film(12));
    t.press(&[Right]);
    let last = *seen(&mut t).last().unwrap();
    assert!((100..=110).contains(&last), "{last}");
    t.run(100);
    assert_eq!(t.b.loud.heard.last(), Some(&5));
    t.press(&[Left, Left]);
    assert!(*seen(&mut t).last().unwrap() < 10);
    // Not over the end
    t.press(&[Right, Right, Right, Right]);
    assert_eq!(t.depth(), 4);
    t.press(&[Power]);
    assert_eq!((t.depth(), t.b.loud.rate), (3, 0));
}
#[test]
fn a_file_that_is_no_video() {
    let mut t = player(crate::film::tests::a_film(1));
    t.press(&[Power, Right, Key::Ok]);
    assert_eq!(
        (t.depth(), t.app.words.map(|w| w.0)),
        (3, Some(Settings::default().texts().not_played))
    );
}

/// Music, with three songs of 12 s, one that is none, and a story
fn music() -> Test {
    let song = crate::song::tests::a_song(20);
    let files = [
        ("MP3/b.mp3", &song[..]),
        ("MP3/A.MP3", &song),
        ("MP3/._A.MP3", &song),
        ("MP3/c.Mp3", b"no song"),
        ("MP3/notes.txt", b"no song"),
        ("STORY/a story.mp3", &song),
    ];
    let files = files.map(|(n, d)| (n.to_string(), d.to_vec()));
    let mut t = Test::with(Cable::None, true, files.into());
    t.press(&[Right, Right, Right, Key::Ok]);
    t.run(100);
    assert_eq!((t.depth(), t.b.loud.opened), (2, 0));
    t
}
const TWELVE: usize = 20 * 44_100 * 6 / 10;
#[test]
fn a_song_is_heard_whole_across_pauses() {
    let mut t = music();
    t.press(&[Key::Ok]);
    for pause in [700, 1230, 4000] {
        t.run(pause);
        t.press(&[Key::Ok]);
        let heard = t.b.loud.heard.len();
        t.run(2000);
        assert_eq!((t.b.loud.rate, t.b.loud.heard.len()), (0, heard));
        t.press(&[Key::Ok]);
    }
    let mut whole = crate::song::tests::all(&crate::song::tests::a_song(20));
    assert!(whole.len() >= TWELVE);
    t.run(3000);
    let heard = &t.b.loud.heard;
    assert!(heard.len() > 9 * 44_100 && whole.starts_with(heard));
    // Then the next one
    t.run(5000);
    whole.extend_from_within(..);
    assert!(t.b.loud.heard.len() > TWELVE + 44_100 && whole.starts_with(&t.b.loud.heard));
    assert_eq!((t.depth(), t.b.loud.rate), (3, 44_100));
}
#[test]
fn from_song_to_song() {
    let mut t = music();
    t.press(&[Key::Ok]);
    t.run(500);
    let opened = t.b.loud.opened;
    // Past the one that is none, to the story, which is the last
    t.press(&[Right]);
    t.run(200);
    assert_eq!(t.b.loud.opened, opened + 1);
    t.press(&[Right]);
    t.run(1500);
    assert_eq!((t.b.loud.opened, t.b.loud.rate), (opened + 1, 0));
    t.run(700);
    assert_eq!((t.b.loud.opened, t.b.loud.rate), (opened + 2, 44_100));
    t.run(TWELVE as u64 / 44 + 1000);
    assert_eq!((t.depth(), t.b.loud.rate), (2, 0));
    // The list is at the last one played. Left: to the start of a song, or to the one before
    t.press(&[Key::Ok]);
    t.run(4000);
    t.press(&[Left]);
    t.run(300);
    assert_eq!((t.b.loud.opened, t.b.loud.rate), (opened + 4, 44_100));
    t.press(&[Left]);
    t.run(300);
    assert_eq!((t.b.loud.opened, t.b.loud.rate), (opened + 4, 0));
    t.press(&[Power]);
    assert_eq!(t.depth(), 2);
}
#[test]
fn moves_in_a_song() {
    let mut t = music();
    t.press(&[Key::Ok]);
    let heard = |t: &Test| t.b.loud.heard.len();
    // One jump, and the key let go: the same song, 5 s further on
    t.hold(Right, 560);
    let before = heard(&t);
    t.run(TWELVE as u64 / 44 - 5700);
    assert!(heard(&t) - before > 5 * 44_100, "{}", heard(&t) - before);
    assert_eq!(t.depth(), 3);
    // Held for long: to the end and no further, then back to the start
    let mut t = music();
    t.press(&[Key::Ok]);
    t.hold(Right, 2000);
    t.hold(Left, 2000);
    let before = heard(&t);
    t.run(11_500);
    assert!(heard(&t) - before > 11 * 44_100);
    // The volume
    let volume = t.get(Item::Volume);
    t.press(&[Projector, Projector, Key::Shutter]);
    assert_eq!(t.b.volume, volume + 1);
}
#[test]
fn music_in_the_dark() {
    let mut t = music();
    let long: Vec<u8> = crate::song::tests::a_song(700);
    t.b.files.files.insert("MP3/A.MP3".into(), long);
    t.press(&[Key::Ok]);
    assert_eq!(t.run(390_000), State::Running);
    assert!(!t.b.light && t.b.loud.rate > 0);
    // The key only lights the screen; a pause lets the camera go off
    t.press(&[Key::Ok]);
    assert!(t.b.light && t.b.loud.rate > 0);
    t.press(&[Key::Ok]);
    assert_eq!(t.run(301_000), State::Off);
    assert_eq!(t.b.loud.rate, 0);
}
#[test]
fn music_without_a_card() {
    let mut t = music();
    t.press(&[Key::Ok]);
    t.run(500);
    t.b.files.card = false;
    t.run(1500);
    assert_eq!((t.depth(), t.b.loud.rate), (2, 0));
    t.press(&[Key::Ok]);
    assert_eq!(t.depth(), 2);
    t.b.files.card = true;
    t.b.files.files.clear();
    t.run(1500);
    t.press(&[Key::Ok, Right]);
    assert_eq!(t.depth(), 2);
}

/// Ours runs, the same in both slots, and the card has another one; the chosen row is Update.
fn with_an_update(file: Option<Vec<u8>>) -> Test {
    let files = file.map(|f| (update::FILE.to_string(), f));
    let mut t = Test::ours(files.into_iter().collect());
    t.press(&[Left, Left, Key::Ok, Left, Left, Left, Left]);
    assert_eq!(t.depth(), 2);
    t
}
fn says(t: &Test) -> Option<&'static str> {
    t.app.words.map(|w| w.0)
}
#[test]
fn an_update() {
    let texts = Settings::default().texts();
    let mut t = with_an_update(Some(file(&some(2))));
    let before = t.b.chip.data[Part::First.range()].to_vec();
    // It begins on No
    t.press(&[Key::Ok]);
    t.run(100);
    assert_eq!(t.depth(), 3);
    t.press(&[Key::Ok]);
    t.press(&[Key::Ok, Left, Projector, Power]);
    assert_eq!((t.depth(), t.b.chip.operations, says(&t)), (2, 0, None));
    // The battery is too low, unless there is a cable
    t.b.raw = 460;
    t.run(4000);
    t.press(&[Key::Ok, Left, Key::Ok]);
    assert_eq!(
        (t.depth(), t.b.chip.operations, says(&t)),
        (2, 0, Some(texts.too_empty))
    );
    t.b.cable = Cable::In;
    t.press(&[Key::Ok, Left, Key::Ok]);
    t.run(100);
    assert_eq!(t.depth(), 3);
    t.press(&[Key::Ok]);
    assert_eq!(t.depth(), 2);
    assert_eq!(t.b.chip.starts(), Some(&some(2)[..]));
    assert!(
        t.b.chip.data[Part::First.range()] == before[..],
        "the one that runs stays"
    );
    // Once more: over the same slot, which does not run yet
    t.press(&[Key::Ok, Left, Key::Ok]);
    t.run(100);
    assert!(t.b.chip.data[Part::First.range()] == before[..]);
    assert_eq!(t.b.chip.starts(), Some(&some(2)[..]));
}
#[test]
fn an_update_that_is_interrupted() {
    let mut operations = 0;
    for cut in 0.. {
        let mut t = with_an_update(Some(file(&some(2))));
        t.b.chip.cut = Some(cut);
        t.press(&[Key::Ok]);
        t.run(100);
        t.press(&[Left, Key::Ok]);
        t.run(100);
        if t.b.chip.operations <= cut {
            operations = cut;
            break;
        }
        assert_eq!(says(&t), Some(Settings::default().texts().update_fails));
        assert_eq!(t.b.chip.starts(), Some(&some(1)[..]), "cut at {cut}");
        // The next attempt works
        t.b.chip.cut = None;
        t.press(&[Key::Ok]);
        t.run(100);
        t.press(&[Left, Key::Ok]);
        t.run(100);
        assert_eq!(t.b.chip.starts(), Some(&some(2)[..]), "after a cut at {cut}");
    }
    // Four sectors erased and programmed, and the record
    assert_eq!(operations, 9);
}
#[test]
fn updates_that_are_refused() {
    let t = Settings::default().texts();
    let good = file(&some(2));
    let changed = |at: usize| {
        let mut f = good.clone();
        f[at] ^= 1;
        f
    };
    let mut foreign = changed(8);
    seal(&mut foreign);
    let last = good.len() - 1;
    for (file, words) in [
        (None, t.no_update),
        (Some(vec![]), t.update_damaged),
        (Some(changed(40)), t.update_damaged),
        (Some(changed(36)), t.update_damaged),
        (Some(changed(last)), t.update_damaged),
        (Some(changed(5000)), t.update_damaged),
        (Some(good[..last].to_vec()), t.update_damaged),
        (Some(foreign), t.update_foreign),
    ] {
        let mut t = with_an_update(file);
        t.press(&[Key::Ok]);
        t.run(200);
        assert_eq!((t.depth(), says(&t), t.b.chip.operations), (2, Some(words), 0));
    }
    // The checksum in the header is wrong, though the header itself is sound
    let mut wrong = changed(36);
    seal(&mut wrong);
    let mut test = with_an_update(Some(wrong));
    test.press(&[Key::Ok]);
    test.run(200);
    assert_eq!((says(&test), test.b.chip.operations), (Some(t.update_damaged), 0));
    // A program from a computer: the flash is not ours
    let mut test = with_an_update(Some(good.clone()));
    test.b.chip.running = None;
    test.press(&[Key::Ok]);
    test.run(200);
    assert_eq!((says(&test), test.b.chip.operations), (Some(t.not_here), 0));
    // Another card: the question was not about it
    let mut test = with_an_update(Some(good));
    test.press(&[Key::Ok]);
    test.run(200);
    test.b.files.card = false;
    test.run(1500);
    assert_eq!((test.depth(), test.b.chip.operations), (2, 0));
}
/// Whatever is read after the check: only what the checksum allows gets a record.
#[test]
fn a_file_that_changes_under_way() {
    let mut t = with_an_update(None);
    let good = file(&some(2));
    let header = update::Header::read(good.first_chunk().unwrap(), good.len() as u64).unwrap();
    let mut other = crate::film::tests::Memory(file(&some(3)));
    let done = update::install(&mut other, &header, &mut t.b, &mut |_, _| {});
    assert_eq!(done, Err(Broken));
    assert_eq!(t.b.chip.starts(), Some(&some(1)[..]));
}

#[test]
fn a_cable_with_the_check_mark_held() {
    for (key, cable, expected) in [(Key::Ok, Cable::In, 1), (Left, Cable::In, 0)] {
        let mut t = Test::new();
        // The key opens Settings: the camera does not come back from the USB mode, this one does
        t.press(&[Left, Left]);
        t.b.projector = true;
        t.b.event = Some(Event::Pressed(key));
        t.run(300);
        assert_eq!(t.b.repaired, 0);
        t.b.cable = cable;
        t.run(10);
        assert_eq!((t.b.repaired, t.b.projector), (expected, expected == 0));
    }
    // The cable first, then the key: nothing. Nor when the cable goes
    let mut t = Test::with(Cable::In, true, BTreeMap::new());
    t.b.event = Some(Event::Pressed(Key::Ok));
    t.run(300);
    t.b.cable = Cable::None;
    t.run(300);
    assert_eq!(t.b.repaired, 0);
}

/// On a Friday, 1 January 2027, with an alarm that is on, the camera in the home menu
fn with_alarm(alarm: &str, (hour, minute, second): (u8, u8, u8)) -> Test {
    let mut t = Test::ours(BTreeMap::new());
    t.b.date = DateTime::new(2027, 1, 1, hour, minute, second);
    t.app.settings.alarm = Alarm::from_text(alarm).unwrap();
    t.app.settings.set(Item::Volume, 0);
    t.ticks = true;
    t
}
fn seven(day: u8) -> Option<DateTime> {
    DateTime::new(2027, 1, day, 7, 0, 0)
}
const DAILY: &str = "on 07:00 1234567";

#[test]
fn setting_the_alarm() {
    let mut t = with_alarm("off 07:00 6", (12, 0, 0));
    // Tools, Alarm clock: an hour later, two minutes earlier, and on
    t.press(&[Left, Left, Left, Key::Ok, Right, Right, Right, Key::Ok]);
    t.press(&[Projector, Right, Key::Shutter, Key::Shutter]);
    assert_eq!(t.b.armed, None);
    t.press(&[Key::Ok]);
    assert_eq!(t.b.armed, DateTime::new(2027, 1, 2, 8, 58, 0));
    // Saturday goes, the only day: off
    t.press(&[Left, Left, Left, Key::Ok]);
    assert_eq!((t.b.armed, t.app.settings.alarm.is_on()), (None, false));
    t.press(&[Right, Right, Key::Ok]);
    assert_eq!(says(&t), Some(t.app.settings.texts().no_day));
    // Sunday, then on
    t.press(&[Left, Key::Ok, Right, Right, Key::Ok]);
    assert_eq!(t.b.armed, DateTime::new(2027, 1, 3, 8, 58, 0));
    assert_eq!(t.b.chip.operations, 0);
    t.press(&[Power, Power]);
    assert_eq!(store::load(&t.b.chip).alarm.to_text(), "on 08:58 7");
}
#[test]
fn the_alarm_rings_in_the_dark_until_a_key() {
    let mut t = with_alarm(DAILY, (6, 55, 30));
    assert_eq!(t.run(269_000), State::Running);
    assert!(!t.b.light && t.b.tones.is_empty() && t.b.armed == seven(1));
    t.run(3000);
    assert!(t.b.light && t.b.tones.len() > 4 && t.b.volume == 5);
    assert_eq!((t.depth(), t.b.armed), (2, seven(2)));
    t.b.tones.clear();
    t.press(&[Key::Ok]);
    // The key ends it and does nothing else; the volume is the one chosen
    assert_eq!((t.depth(), t.b.volume), (1, 0));
    t.b.tones.clear();
    assert_eq!(t.run(290_000), State::Running);
    assert!(t.b.tones.is_empty());
    assert_eq!(t.run(20_000), State::Off);
    assert_eq!(t.b.armed, seven(2));
}
#[test]
fn the_alarm_ends_by_itself() {
    let mut t = with_alarm(DAILY, (6, 59, 58));
    t.run(290_000);
    assert_eq!((t.depth(), t.b.light), (2, true));
    t.run(15_000);
    assert_eq!((t.depth(), t.b.volume), (1, 0));
    // It has kept the camera on, which was not switched on by it
    assert_eq!(t.run(280_000), State::Running);
}
#[test]
fn the_alarm_waits_for_the_end_of_a_video() {
    let film = |minutes: u64| {
        let mut t = with_alarm(DAILY, (6, 59, 50));
        t.press(&[Right, Key::Ok]);
        t.run(100);
        t.press(&PHOTO);
        t.b.tones.clear();
        t.run(minutes * 60_000);
        assert!(t.b.film.is_some() && t.b.tones.is_empty() && t.depth() == 2);
        t.press(&[Key::Ok]);
        t.run(3000);
        (t.depth(), t.b.armed)
    };
    assert_eq!(film(4), (3, seven(2)));
    assert_eq!(film(6), (2, seven(2)));
}
#[test]
fn music_pauses_for_the_alarm() {
    let mut t = music();
    t.press(&[Key::Ok]);
    t.run(1000);
    assert!(t.b.loud.rate > 0);
    let depth = t.depth();
    t.ticks = true;
    t.app.settings.alarm = Alarm::from_text(DAILY).unwrap();
    t.b.date = DateTime::new(2027, 1, 1, 6, 59, 58);
    t.run(4000);
    assert_eq!((t.b.loud.rate, t.depth()), (0, depth + 1));
    t.press(&[Key::Ok, Key::Ok]);
    t.run(100);
    assert!(t.b.loud.rate > 0 && t.depth() == depth);
}
/// Switched on by the alarm, or kept on by a cable
#[test]
fn woken_by_the_alarm() {
    let woken = |second| {
        let mut t = with_alarm(DAILY, (6, 59, second));
        t.b.armed = seven(1);
        let settings = *t.app.settings();
        t.app = App::woken(settings, &mut t.b);
        t
    };
    let mut t = woken(56);
    t.run(3000);
    assert!(!t.b.light && t.b.tones.is_empty());
    t.run(3000);
    assert!(t.b.light && t.b.tones.len() > 4 && t.b.armed == seven(2));
    assert_eq!(t.run(290_000), State::Running);
    assert_eq!(t.run(10_000), State::Off);
    // After a key it stays on as usual
    let mut t = woken(59);
    t.run(3000);
    t.press(&[Left]);
    assert_eq!((t.depth(), t.run(200_000)), (1, State::Running));
}
/// An app has run at the time of the alarm; or it has rung before the app began.
#[test]
fn back_from_an_app() {
    for (armed, depth) in [(seven(1), 3), (seven(2), 2)] {
        let mut t = with_alarm(DAILY, (7, 2, 0));
        store::save(&mut t.b.chip, &t.app.settings).unwrap();
        (t.b.armed, t.b.returned) = (armed, Some(0));
        t.app = App::new(&mut t.b);
        t.run(100);
        assert_eq!((t.depth(), t.b.armed), (depth, seven(2)));
    }
}
