//! The whole firmware on a camera that is only memory.
use super::*;
use crate::board::{AppFile, Files};
use crate::settings::Item;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use h92::clock::DateTime;
use h92::keys::Event;
use h92::screen::{Frame, HEIGHT, WIDTH};
use Key::{Left, Power, Projector, Right};

struct Memory {
    files: BTreeMap<String, Vec<u8>>,
    card: bool,
}
impl Files for Memory {
    fn read(&mut self, path: &str) -> Result<Vec<u8>, FileError> {
        if !self.card {
            return Err(FileError::NoCard);
        }
        self.files.get(path).cloned().ok_or(FileError::NotFound)
    }
    fn write(&mut self, path: &str, content: &[u8]) -> Result<(), FileError> {
        if !self.card {
            return Err(FileError::NoCard);
        }
        self.files.insert(path.to_string(), content.to_vec());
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

struct Fake {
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
    started: Option<(String, u32)>,
    returned: Option<u32>,
    date: Option<DateTime>,
    lent: u32,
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
    fn lend_card(&mut self) -> bool {
        self.lent += 1;
        self.lent == 1
    }
}

struct Test {
    app: App,
    b: Fake,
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
            projector: true,
            tones: vec![],
            volume: 99,
            files: Memory { files, card },
            started: None,
            returned: None,
            date: None,
            lent: 0,
        };
        let app = App::new(&mut b);
        Test { app, b }
    }
    fn new() -> Test {
        Test::with(Cable::None, true, BTreeMap::new())
    }
    fn run(&mut self, ms: u64) -> State {
        for _ in 0..ms / 10 {
            self.b.now = self.b.now + Micros::from_millis(10);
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
fn a_setting_is_kept_on_the_card() {
    let mut t = Test::new();
    t.press(&TO_SETTINGS);
    t.press(&[Right, Key::Ok, Right, Right, Key::Ok]);
    assert_eq!((t.depth(), t.get(Item::PhotoSize)), (2, 2));
    let files = t.b.files.files;
    assert!(String::from_utf8(files[settings::FILE].clone())
        .unwrap()
        .contains("photo=5M"));
    assert_eq!(Test::with(Cable::None, true, files).get(Item::PhotoSize), 2);
}
#[test]
fn a_volume_left_with_the_power_key_is_kept_too() {
    let mut t = Test::new();
    t.press(&TO_SETTINGS);
    t.press(&[Key::Ok, Right, Right, Power]);
    assert_eq!(t.depth(), 2);
    assert_eq!(
        Settings::from_file(&t.b.files.files[settings::FILE]).get(Item::Volume),
        7
    );
}
#[test]
fn without_a_card_it_says_so_once() {
    let mut t = Test::with(Cable::None, false, BTreeMap::new());
    t.press(&TO_SETTINGS);
    t.press(&[Key::Ok, Right, Key::Ok]);
    assert!(t.app.words.is_some() && t.app.no_card);
    t.run(2500);
    t.press(&[Power]);
    assert!(t.app.words.is_none() && t.get(Item::Volume) == 6);
}
#[test]
fn defaults_ask_first() {
    let mut t = Test::new();
    t.app.settings.set(Item::PhotoSize, 3);
    t.app.settings.set(Item::Language, 1);
    t.press(&TO_SETTINGS);
    t.press(&[Left, Left, Key::Ok, Key::Ok]);
    assert_eq!(t.get(Item::PhotoSize), 3);
    t.press(&[Key::Ok, Left, Key::Ok]);
    assert_eq!((t.get(Item::PhotoSize), t.get(Item::Language)), (0, 1));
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
    t.b.cable = Cable::Computer;
    t.hold(Projector, 1000);
    assert!(t.b.projector);
    t.b.cable = Cable::Charger;
    t.run(20);
    assert!(!t.b.projector);
    t.hold(Projector, 1000);
    assert!(!t.b.projector);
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
    t.b.cable = Cable::Charger;
    t.b.raw = 400;
    assert_eq!(t.run(5000), State::Running);
}
#[test]
fn a_charger_at_the_start() {
    let mut t = Test::with(Cable::Charger, true, BTreeMap::new());
    t.run(400_000);
    assert_eq!(t.depth(), 2);
    t.press(&[Key::Ok, Key::Ok]);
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
    t.b.cable = Cable::Charger;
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
fn the_settings_of_a_card_put_in_later() {
    let files = [(settings::FILE.to_string(), b"language=fr".to_vec())];
    let mut t = Test::with(Cable::None, false, files.into());
    t.run(1500);
    assert!(t.get(Item::Language) == 0 && t.app.no_card);
    t.b.files.card = true;
    t.run(1500);
    assert!(t.get(Item::Language) == 1 && !t.app.no_card);
}
#[test]
fn the_date() {
    let mut t = Test::new();
    t.b.date = DateTime::new(2028, 2, 1, 9, 5, 0);
    t.press(&TO_SETTINGS);
    // The 31st of February is refused, the 29th is there in 2028
    t.press(&[Left, Left, Left, Key::Ok, Key::Shutter, Key::Ok]);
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
