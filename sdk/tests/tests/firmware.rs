//! Our firmware in the emulator. Each test leaves its pictures in `sdk/target/pictures`, to be looked at.
use h92_app_tests::{Camera, SECOND, built, close, empty_card, files, fill, read};
use h92emu::machine::Stop;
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
    ELF.get_or_init(|| std::fs::read(built("firmware", "--bin", "firmware")).unwrap())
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
        Firmware::with(None, flash, power)
    }
    fn with(card: Option<Vec<u8>>, flash: bool, power: u32) -> Firmware {
        let mut c = Camera::with_app(card, elf());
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
    /// Pictures on the screen in a second
    fn rate(&mut self) -> u64 {
        let before = self.0.m.bus.screen.count;
        self.run(1000);
        self.0.m.bus.screen.count - before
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
fn tools() {
    let mut f = Firmware::app();
    f.press(&[LEFT, LEFT, LEFT, OK]);
    f.picture("tools");
    f.press(&[OK]);
    // From 5: 5 x 8 =, along the keys on the screen
    f.press(&[OK, RIGHT, RIGHT, OK, LEFT, LEFT, PROJECTOR, OK]);
    f.press(&[LEFT, LEFT, PROJECTOR, OK]);
    f.picture("calculator");
    f.power(200);
    f.press(&[RIGHT, OK]);
    f.picture("stop-watch-0");
    f.press(&[OK]);
    f.run(3000);
    f.picture("stop-watch");
    f.press(&[OK]);
    f.picture("stop-watch-stopped");
    f.power(200);
    f.press(&[RIGHT, OK]);
    f.picture("count-down-set");
    f.press(&[SHUTTER, SHUTTER, SHUTTER, RIGHT, PROJECTOR, OK]);
    f.run(1000);
    f.picture("count-down");
    f.0.m.take_sound();
    f.run(5000);
    f.picture("count-down-rings");
    let sound = f.0.m.take_sound();
    assert!(sound.iter().any(|s| s.unsigned_abs() > 2000), "it rings");
}

/// A card with these files, and a folder for apps.
fn card(contents: &[(&str, &[u8])]) -> Vec<u8> {
    let mut card = empty_card(40, fatfs::FatType::Fat32);
    files(&mut card).root_dir().create_dir("APPS").unwrap();
    fill(&mut card, contents);
    card
}

#[test]
fn settings_on_the_card() {
    let mut f = Firmware::with(Some(card(&[])), false, 0);
    f.run(700);
    f.picture("home-card");
    f.press(&[LEFT, LEFT, OK, LEFT, LEFT, LEFT, LEFT, OK, RIGHT, OK]);
    f.picture("settings-saved");
    let mut after = f.0.card().to_vec();
    let content = read(&files(&mut after), "SYSTEM/H92.CFG");
    assert!(String::from_utf8(content).unwrap().contains("language=fr\r\n"));
    // It starts with them the next time, and also when the card comes later
    let mut g = Firmware::with(Some(after.clone()), false, 0);
    g.run(700);
    let french = g.picture("home-card-fr");
    let mut g = Firmware::app();
    assert!(g.picture("home-no-card") != french);
    g.0.m.bus.per.sdc.card = Some(h92emu::periph::sdc::Card::new(after));
    g.run(2000);
    assert!(g.picture("home-card-later") == french);
}

/// An app starts from the list and comes back to it: also when our firmware came from the flash, where the power key must be
/// held at the start, and on a charger.
#[test]
fn apps() {
    let hello = std::fs::read(built("h92", "--example", "hello")).unwrap();
    let launcher = std::fs::read(built("launcher", "--bin", "launcher")).unwrap();
    let apps: [(&str, &[u8]); 4] = [
        ("APPS/hello.elf", &hello),
        ("APPS/launcher.elf", &launcher),
        ("APPS/not an app.elf", b"text"),
        (
            "APPS/a name that is much too long for the screen of this camera.elf",
            &hello,
        ),
    ];
    for flash in [false, true] {
        let mut f = Firmware::with(Some(card(&apps)), flash, KEY);
        f.run(500);
        f.0.m.power_key(false);
        f.run(500);
        f.press(&[LEFT, LEFT, LEFT, LEFT, OK]);
        f.run(1000);
        f.picture("apps");
        f.press(&[RIGHT]);
        let list = f.picture("apps-hello");
        f.press(&[OK]);
        f.run(1500);
        assert!(f.picture("app-runs") != list);
        // `hello` ends with this key
        f.power(200);
        f.run(2000);
        assert!(f.picture("apps-back") == list, "not back in the list");
        f.press(&[LEFT, LEFT, OK]);
        f.picture("app-fails");
        f.power(200);
        f.picture("home-after-apps");
    }
}

#[test]
fn date_and_calendar() {
    let mut f = Firmware::app();
    // From 1 January 2026, the emulator's date: to 3 July 2027, 1:00
    f.press(&[LEFT, LEFT, OK, LEFT, LEFT, LEFT, OK]);
    f.picture("date");
    f.press(&[PROJECTOR, PROJECTOR, RIGHT]);
    f.press(&[PROJECTOR; 6]);
    f.press(&[RIGHT, PROJECTOR, RIGHT, PROJECTOR]);
    f.picture("date-set");
    f.press(&[OK]);
    f.run(2500);
    f.picture("settings-with-time");
    f.power(200);
    f.press(&[LEFT, OK, LEFT, OK]);
    let month = f.picture("calendar");
    f.press(&[RIGHT]);
    assert!(f.picture("calendar-next") != month);
    f.press(&[OK]);
    assert!(f.picture("calendar") == month);
    // The clock keeps it over a power-off
    f.power(1100);
    f.end(3000);
    f.0.m.restart();
    f.0.m.bus.per.sys.power = 0;
    f.0.m.start_app(elf()).unwrap();
    f.run(700);
    f.press(&[LEFT, LEFT, LEFT, OK, LEFT, OK]);
    assert!(f.picture("calendar") == month);
}

#[test]
fn the_card_for_a_computer() {
    let mut f = Firmware::with(Some(card(&[("PHOTO/x.txt", b"x")])), false, CABLE);
    f.0.m.plug_in_computer();
    f.run(700);
    f.press(&[LEFT, OK]);
    f.picture("computer");
    let device = f.0.m.enumerated(3.0).unwrap();
    assert_eq!(device.id(), (0x1209, 1));
    // The question for a disk's units: one
    assert_eq!(f.0.m.control_in([0xA1, 0xFE, 0, 0, 0, 0, 1, 0]).unwrap(), [0]);
    f.press(&[OK]);
    f.run(500);
    f.picture("computer-after");
    f.press(&[OK]);
    f.run(500);
    f.picture("computer-again");
}

/// The test picture, in an area of the screen.
fn shows_the_scene(f: &Firmware, (left, top): (usize, usize), (width, height): (usize, usize)) {
    for (x, y, colour) in [
        (60, 90, [255, 255, 0]),
        (100, 90, [0, 255, 255]),
        (140, 90, [0, 255, 0]),
        (180, 90, [255, 0, 255]),
        (220, 90, [255, 0, 0]),
        (260, 90, [0, 0, 255]),
        (160, 140, [40, 70, 110]),
    ] {
        let p = f.0.m.bus.screen.pixel(left + x * width / 320, top + y * height / 240);
        assert!(close(p, colour, 24), "({x}, {y}) is {p:?}, not {colour:?}");
    }
}
/// Width and height in a JPEG file's header
fn jpeg_size(d: &[u8]) -> (usize, usize) {
    let at = d.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    let side = |at: usize| (d[at] as usize) << 8 | d[at + 1] as usize;
    (side(at + 7), side(at + 5))
}

#[test]
fn photos() {
    let mut f = Firmware::with(Some(card(&[("PHOTO/PHO00041.JPG", b"another")])), false, 0);
    f.run(700);
    f.press(&[SHUTTER]);
    f.run(1500);
    f.picture("camera-live");
    shows_the_scene(&f, (0, 0), (320, 240));
    let plain = f.rate();
    f.press(&[SHUTTER]);
    f.run(400);
    f.picture("camera-photo");
    shows_the_scene(&f, (0, 0), (320, 240));
    f.run(1500);
    // Grey, twice as large
    f.press(&[RIGHT]);
    f.run(300);
    f.picture("camera-grey");
    f.hold(RIGHT, 1200);
    f.run(300);
    f.picture("camera-zoom");
    let changed = f.rate();
    println!("{plain} live pictures in a second, {changed} with zoom and effect");
    assert!(plain >= 25 && changed >= 15);
    f.press(&[SHUTTER]);
    f.run(3000);
    f.press(&[LEFT, OK]);
    f.run(300);
    f.picture("camera-timer");
    f.press(&[SHUTTER]);
    f.run(1000);
    f.picture("camera-counts");
    f.run(4500);
    f.press(&[OK, OK, OK]);
    f.picture("camera-burst");
    f.press(&[SHUTTER]);
    f.run(4000);
    let said = f.0.said();
    f.power(200);
    f.run(300);
    f.picture("camera-left");
    // Of the card, only that it has no settings yet
    assert!(!said.contains("photo:") && said.matches("card:").count() == 1, "{said}");
    // The sensor is off
    let lines = |f: &Firmware| f.0.m.bus.per.scaler[1].last_camera_line;
    let last = lines(&f);
    f.run(300);
    assert_eq!(lines(&f), last);

    let mut after = f.0.card().to_vec();
    let card = files(&mut after);
    assert_eq!(read(&card, "PHOTO/PHO00041.JPG"), b"another");
    let folder = card.root_dir().open_dir("PHOTO").unwrap();
    let sizes: Vec<_> = folder
        .iter()
        .map(|e| e.unwrap())
        .filter(|e| e.is_file() && e.file_name() != "PHO00041.JPG")
        .map(|e| {
            let d = read(&card, &format!("PHOTO/{}", e.file_name()));
            let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
            std::fs::write(out.join(e.file_name()), &d).unwrap();
            (e.file_name(), jpeg_size(&d))
        })
        .collect();
    let zoomed = [(480, 360); 5];
    let expected = std::iter::once((960, 720)).chain(zoomed);
    let expected: Vec<_> = (42..).map(|n| format!("PHO{n:05}.JPG")).zip(expected).collect();
    assert_eq!(sizes, expected);
    drop(folder);
    drop(card);

    // The stock firmware's Album shows the last one
    let mut m = h92_app_tests::stock_firmware();
    m.bus.per.sdc.card = Some(h92emu::periph::sdc::Card::new(after));
    m.power_key(true);
    m.run_for(1.2);
    m.power_key(false);
    m.run_for(4.0);
    for key in [RIGHT, RIGHT, OK, OK] {
        m.hold(Some(key));
        m.run_for(0.15);
        m.hold(None);
        m.run_for(1.5);
    }
    let f = Firmware(Camera { m });
    f.picture("camera-in-the-stock-album");
}

/// What stops a photo: no card, and a card that is full. The live picture goes on.
#[test]
fn photos_that_cannot_be_kept() {
    let mut f = Firmware::app();
    f.press(&[SHUTTER]);
    f.run(1500);
    f.press(&[SHUTTER]);
    f.run(500);
    f.picture("camera-no-card");
    shows_the_scene(&f, (0, 0), (320, 240));
    let mut full = empty_card(40, fatfs::FatType::Fat32);
    let free = files(&mut full).stats().unwrap().free_clusters() as usize * 512;
    // Room for the folder and less than a photo
    fill(&mut full, &[("big", &vec![0; free - 8 * 512])]);
    f.0.m.bus.per.sdc.card = Some(h92emu::periph::sdc::Card::new(full));
    f.run(3000);
    f.press(&[SHUTTER]);
    f.run(1500);
    f.picture("camera-full");
    let mut after = f.0.card().to_vec();
    let on_it = files(&mut after);
    let folder = on_it.root_dir().open_dir("PHOTO").unwrap();
    assert_eq!(folder.iter().filter(|e| e.as_ref().unwrap().is_file()).count(), 0);
}

#[test]
fn apps_without_a_card() {
    let mut f = Firmware::app();
    f.press(&[LEFT, LEFT, LEFT, LEFT, OK]);
    f.run(500);
    f.picture("apps-no-card");
    f.0.m.bus.per.sdc.card = Some(h92emu::periph::sdc::Card::new(card(&[])));
    f.run(3000);
    f.picture("apps-none");
}

/// As it goes to the camera when nobody is to be disturbed: every sound of the firmware, and none is heard.
#[test]
fn mute() {
    let sdk = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut cargo = std::process::Command::new("cargo");
    for (key, _) in std::env::vars() {
        if key.starts_with("CARGO") || key.starts_with("RUSTUP_TOOLCHAIN") || key.starts_with("RUSTC") {
            cargo.env_remove(key);
        }
    }
    let options = ["build", "--release", "--quiet", "-p", "firmware", "--features", "mute"];
    let folder = ["--target-dir", "target/mute"];
    let done = cargo.current_dir(&sdk).args(options).args(folder).status().unwrap();
    assert!(done.success());
    let elf = std::fs::read(sdk.join("target/mute/armv4t-none-eabi/release/firmware")).unwrap();
    let mut f = Firmware(Camera::with_app(None, &elf));
    f.run(700);
    // To the count down, which rings
    f.press(&[LEFT, LEFT, LEFT, OK, RIGHT, RIGHT, OK, SHUTTER, SHUTTER, SHUTTER]);
    f.press(&[RIGHT, PROJECTOR, OK]);
    f.run(6000);
    const VOLUME: u32 = 0xC00E_002C;
    let volume = f.0.m.bus.per.latched(VOLUME) & 63;
    let sound = f.0.m.take_sound();
    assert!(sound.len() > 10_000 && sound.iter().all(|s| *s == 0) && volume == 0);
}
