//! Our firmware in the emulator. Each test leaves its pictures in `sdk/target/pictures`, to be looked at.
use h92emu::machine::Stop;
use sdk_tests::{build, segments, Camera, SECOND};
use std::path::PathBuf;
use std::sync::OnceLock;

const PROJECTOR: u32 = 2;
const LEFT: u32 = 7;
const RIGHT: u32 = 8;
const SHUTTER: u32 = 12;
const OK: u32 = 1;
const KEY: u32 = 1;
const CABLE: u32 = 4;
const MS: u64 = SECOND / 1000;

fn elf() -> &'static [u8] {
    static ELF: OnceLock<Vec<u8>> = OnceLock::new();
    ELF.get_or_init(|| std::fs::read(build("firmware", "--bin", "firmware")).unwrap())
}

/// The address of a symbol, from the ELF file's table.
fn symbol(elf: &[u8], name: &str) -> u32 {
    let half = |at: usize| u16::from_le_bytes(elf[at..at + 2].try_into().unwrap()) as usize;
    let word = |at: usize| u32::from_le_bytes(elf[at..at + 4].try_into().unwrap()) as usize;
    let section = |i: usize| word(32) + i * half(46);
    const SYMBOLS: usize = 2;
    let table = (0..half(48)).map(section).find(|&s| word(s + 4) == SYMBOLS).unwrap();
    let names = word(section(word(table + 24)) + 16);
    (word(table + 16)..word(table + 16) + word(table + 20))
        .step_by(16)
        .find(|&s| {
            let at = names + word(s);
            elf[at..].starts_with(name.as_bytes()) && elf[at + name.len()] == 0
        })
        .map(|s| word(s + 4) as u32)
        .expect("no such symbol")
}

struct Firmware(Camera);

impl Firmware {
    /// `flash`: as the image for the flash starts, and not as an app does. `power`: the power inputs.
    fn start(flash: bool, power: u32) -> Firmware {
        let mut c = Camera::stock(None, 0);
        c.start(elf());
        assert!(segments(elf()).iter().all(|(at, _)| *at < 0x10_0000));
        if flash {
            c.m.bus.poke32(symbol(elf(), "FROM_FLASH"), 1);
        }
        c.m.bus.per.sys.power = power;
        Firmware(c)
    }
    fn app() -> Firmware {
        let mut f = Firmware::start(false, 0);
        f.run(700);
        f
    }
    fn run(&mut self, ms: u64) {
        self.0.run(ms * MS);
    }
    /// Until it stops, and why
    fn end(&mut self, ms: u64) -> Stop {
        self.0.m.run(ms * MS, &[], |_| {})
    }
    fn press(&mut self, keys: &[u32]) {
        for key in keys {
            self.0.m.hold(Some(*key));
            self.run(80);
            self.0.m.hold(None);
            self.run(200);
        }
    }
    fn hold(&mut self, key: u32, ms: u64) {
        self.0.m.hold(Some(key));
        self.run(ms);
        self.0.m.hold(None);
        self.run(100);
    }
    fn power(&mut self, ms: u64) {
        self.0.m.power_key(true);
        self.run(ms);
        self.0.m.power_key(false);
        self.run(100);
    }
    fn picture(&self, name: &str) -> Vec<u8> {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("{name}.ppm")), self.0.m.bus.screen.ppm()).unwrap();
        self.0.m.bus.screen.rgb()
    }
    fn projects(&self) -> bool {
        self.0.m.bus.projection().is_some()
    }
}

#[test]
fn home_menu_and_its_eight_entries() {
    let mut f = Firmware::app();
    let mut seen = vec![f.picture("home-0")];
    for i in 1..8 {
        f.press(&[RIGHT]);
        let p = f.picture(&format!("home-{i}"));
        assert!(!seen.contains(&p), "entry {i} looks like another");
        seen.push(p);
    }
    f.press(&[RIGHT]);
    assert!(f.picture("home-0") == seen[0], "it goes round");
    f.press(&[SHUTTER]);
    assert!(f.picture("camera") != seen[0]);
    f.power(200);
    assert!(f.picture("home-0") == seen[0], "the power key goes back");
}

#[test]
fn settings_in_two_languages() {
    let mut f = Firmware::app();
    f.press(&[LEFT, LEFT, OK]);
    f.picture("settings");
    f.press(&[OK, RIGHT]);
    f.picture("volume");
    f.power(200);
    f.picture("not-saved");
    f.run(2000);
    f.press(&[RIGHT, OK, RIGHT, RIGHT, RIGHT, RIGHT]);
    f.picture("photo-size");
    f.power(200);
    f.press(&[LEFT, LEFT]);
    f.press(&[OK]);
    f.picture("about");
    f.power(200);
    f.press(&[LEFT, OK]);
    f.picture("defaults");
    f.press(&[OK, LEFT, OK]);
    f.picture("languages");
    let english = f.picture("languages");
    f.press(&[RIGHT, OK]);
    f.run(2500);
    assert!(f.picture("settings-fr") != english);
    f.press(&[RIGHT, OK]);
    f.picture("defaults-fr");
    f.power(200);
    f.power(200);
    f.picture("home-fr");
}

#[test]
fn projector_key() {
    let mut f = Firmware::app();
    f.hold(PROJECTOR, 400);
    assert!(!f.projects());
    f.hold(PROJECTOR, 1000);
    f.picture("projector-on");
    assert!(f.projects());
    f.hold(PROJECTOR, 1000);
    assert!(!f.projects());
}

#[test]
fn power_key_switches_off_with_the_projector_dark() {
    let mut f = Firmware::app();
    f.hold(PROJECTOR, 1000);
    assert!(f.projects());
    f.0.m.power_key(true);
    f.run(1100);
    f.picture("bye");
    assert!(!f.projects(), "the lamp goes out at once");
    // The key keeps the supply, and holding it longer does not restart the camera
    f.run(4000);
    f.0.m.power_key(false);
    assert_eq!(f.end(500), Stop::Off);
}

#[test]
fn from_the_flash_a_short_tap_does_not_start() {
    let mut f = Firmware::start(true, KEY);
    f.run(100);
    f.0.m.power_key(false);
    assert_eq!(f.end(1000), Stop::Off);
}

#[test]
fn from_the_flash_the_held_key_starts_and_a_longer_hold_does_not_switch_off() {
    let mut f = Firmware::start(true, KEY);
    f.run(4000);
    f.0.m.power_key(false);
    f.run(300);
    f.power(1100);
    assert_eq!(f.end(2000), Stop::Off);
}

#[test]
fn charger() {
    let mut f = Firmware::start(true, KEY | CABLE);
    f.run(2600);
    f.0.m.bus.per.sys.power = CABLE;
    f.picture("charging");
    f.press(&[OK]);
    f.hold(PROJECTOR, 1000);
    f.picture("no-projector-on-charger");
    assert!(!f.projects());
    // Off with the charger in: dark, until the key restarts the camera
    f.power(1100);
    f.run(4000);
    f.0.m.bus.per.sys.power = KEY | CABLE;
    assert_eq!(f.end(4000), Stop::Reset);
}

#[test]
fn empty_battery() {
    let mut f = Firmware::app();
    f.0.m.bus.per.adc.battery = 400;
    f.run(4000);
    f.picture("empty");
    assert_eq!(f.end(4000), Stop::Off);
}

#[test]
fn makes_no_sound_yet() {
    let mut f = Firmware::app();
    f.press(&[RIGHT, LEFT, OK]);
    assert!(f.0.m.take_sound().is_empty());
}
