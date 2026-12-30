//! Our firmware in the emulator. Each test leaves its pictures in `sdk/target/pictures`, to be looked at.
use h92_app_tests::{Camera, SECOND, amplitude, built, close, empty_card, files, fill, frequency, read};
use h92emu::computer::Speed;
use h92emu::machine::Stop;
use std::path::PathBuf;
use std::sync::OnceLock;

#[path = "common/flash.rs"]
mod flash;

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
    /// With our own flash, and these settings in it
    fn with_settings(card: Option<Vec<u8>>, settings: &str) -> Firmware {
        let mut f = Firmware::with(card, false, 0);
        let mut flash = flash::image();
        if !settings.is_empty() {
            let mut d = b"H92S\x01\0\0\0".to_vec();
            d.extend((settings.len() as u32).to_le_bytes());
            d.extend(settings.as_bytes());
            d.extend(flash::crc32(&d).to_le_bytes());
            flash[0x70_0000..][..d.len()].copy_from_slice(&d);
        }
        f.0.m.bus.per.flash.data = flash;
        f.run(700);
        f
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
    fn set_date(&mut self, date: &str) {
        use h92emu::periph::rtc::{counter_seconds, parse_date};
        let seconds = counter_seconds(parse_date(date).unwrap()).unwrap();
        self.0.m.bus.per.pmu.set_seconds(seconds);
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
    // It takes 3 s to know that no computer answers
    f.run(5600);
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
fn a_computer_is_no_charger() {
    let mut f = Firmware::start(true, KEY | CABLE);
    f.0.m.plug_in_computer();
    f.run(5000);
    f.0.m.bus.per.sys.power = CABLE;
    f.hold(PROJECTOR, 1000);
    assert!(f.projects());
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

/// Kept in our own flash, whatever the card, and not before the user has left them.
#[test]
fn settings_in_the_flash() {
    let mut f = Firmware::with_settings(Some(card(&[])), "");
    let before = f.0.m.bus.per.flash.data.clone();
    f.press(&[LEFT, LEFT, OK, LEFT, LEFT, LEFT, LEFT, LEFT, LEFT, OK, RIGHT, OK]);
    f.press(&[RIGHT; 6]);
    f.press(&[OK, RIGHT]);
    f.power(200);
    assert_eq!(f.0.m.bus.per.flash.erases, 0);
    f.power(200);
    f.run(100);
    let french = f.picture("home-fr-saved");
    assert_eq!(f.0.m.bus.per.flash.erases, 1);
    let after = f.0.m.bus.per.flash.data.clone();
    let changed: Vec<_> = (0..after.len() / 4096)
        .filter(|s| after[s * 4096..][..4096] != before[s * 4096..][..4096])
        .collect();
    assert_eq!(changed, [0x700]);
    assert!(after[0x70_0000..][..200].windows(13).any(|w| w == b"language=fr\r\n"));
    // The next time, without a card
    let mut g = Firmware(Camera::with_app(None, elf()));
    g.0.m.bus.per.flash.data = after;
    g.run(700);
    assert!(g.picture("home-fr-again") != french, "the card's sign is there");
    g.press(&[LEFT, LEFT, OK]);
    let settings = g.picture("settings-fr-again");
    let mut g = Firmware::app();
    g.press(&[LEFT, LEFT, OK]);
    assert!(g.picture("settings-en") != settings);
}

/// As our firmware is first tried: from RAM, with the stock firmware in the flash. Settings hold until it goes off, and nothing is
/// written: not one command that changes anything goes to the chip.
#[test]
fn the_stock_firmwares_flash_is_never_written() {
    let mut m = h92_app_tests::stock_firmware();
    m.bus.per.uart.echo = false;
    m.power_key(true);
    m.run_for(1.5);
    m.power_key(false);
    m.run_for(4.0);
    // What the stock firmware itself has written
    let (before, erases, programs) = {
        let f = &m.bus.per.flash;
        (f.data.clone(), f.erases, f.programs)
    };
    m.take_over(elf()).unwrap();
    m.insert_card(&[("SYSTEM/H92.UPD".into(), b"H92U".repeat(100))])
        .unwrap();
    let mut f = Firmware(Camera { m });
    f.run(700);
    f.press(&[LEFT, LEFT, OK, OK, RIGHT, RIGHT]);
    f.power(200);
    f.power(200);
    f.picture("settings-not-kept");
    f.run(2500);
    f.press(&[OK, OK]);
    f.picture("settings-hold");
    f.power(200);
    // Update, and going off with something changed
    f.press(&[LEFT, LEFT, LEFT, LEFT, OK]);
    f.run(500);
    f.picture("update-from-ram");
    f.press(&[RIGHT; 4]);
    f.press(&[OK, RIGHT, RIGHT]);
    f.0.m.power_key(true);
    f.run(2500);
    f.0.m.power_key(false);
    let _ = f.end(1000);
    let flash = &f.0.m.bus.per.flash;
    assert!(flash.data == before);
    assert_eq!((flash.erases, flash.programs), (erases, programs));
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
    f.press(&[LEFT, LEFT, OK, LEFT, LEFT, LEFT, LEFT, LEFT, OK]);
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
    // 8 MiB in commands of 1: macOS reads as much of a large card, and gives up after 20 s
    assert_eq!(f.0.m.enumerated(0.0).unwrap().speed, Speed::High);
    let card = f.0.card()[..1 << 20].to_vec();
    let mut read = b"USBC\0\0\0\0\0\0\x10\0\x80\0\x0a\x28\0\0\0\0\0\0\x08\0".to_vec();
    read.resize(31, 0);
    let start = f.0.m.cpu.steps;
    for _ in 0..8 {
        f.0.m.usb_out(2, &read, 1.0).unwrap();
        assert!(f.0.m.usb_in(0x81, 1 << 20, 5.0).unwrap() == card);
        assert_eq!(f.0.m.usb_in(0x81, 13, 1.0).unwrap()[12], 0);
    }
    let seconds = (f.0.m.cpu.steps - start) as f64 / SECOND as f64;
    println!("8 MiB in {seconds:.2} s");
    assert!(seconds < 1.0);
    f.press(&[OK]);
    f.run(500);
    f.picture("computer-after");
    // The link for `tools/remote.py` is back
    f.0.m.enumerated(3.0).unwrap();
    assert_eq!(f.0.m.control_in([0xC1, 0x20, 0, 0, 0, 0, 28, 0]).unwrap().len(), 28);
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
    f.set_date("2027-08-09T10:11:12");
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
    assert!(!said.contains("photo:") && !said.contains("card:"), "{said}");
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
            let time = e.modified();
            assert_eq!((time.date.year, time.date.month, time.date.day), (2027, 8, 9));
            assert_eq!((time.time.hour, time.time.min), (10, 11));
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
    let m = stock_with(after, &[RIGHT, RIGHT, OK, OK]);
    Firmware(Camera { m }).picture("camera-in-the-stock-album");
}

/// The stock firmware with this card, after these keys
fn stock_with(card: Vec<u8>, keys: &[u32]) -> h92emu::machine::Machine {
    stock_with_card(h92emu::periph::sdc::Card::new(card), keys)
}
fn stock_with_card(card: h92emu::periph::sdc::Card, keys: &[u32]) -> h92emu::machine::Machine {
    let mut m = h92_app_tests::stock_firmware();
    m.bus.per.sdc.card = Some(card);
    m.power_key(true);
    m.run_for(1.2);
    m.power_key(false);
    m.run_for(4.0);
    stock_keys(&mut m, keys);
    m
}
fn stock_keys(m: &mut h92emu::machine::Machine, keys: &[u32]) {
    for key in keys {
        m.hold(Some(*key));
        m.run_for(0.15);
        m.hold(None);
        m.run_for(1.5);
    }
}
fn stock_home(m: &mut h92emu::machine::Machine) {
    m.power_key(true);
    m.run_for(0.15);
    m.power_key(false);
    m.run_for(1.5);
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

/// The parts of a video file: pictures, sound, and microseconds from one picture to the next
struct Avi {
    pictures: Vec<Vec<u8>>,
    sound: Vec<i16>,
    picture_us: u32,
}
fn avi(d: &[u8]) -> Avi {
    let word = |at: usize| u32::from_le_bytes(d[at..at + 4].try_into().unwrap()) as usize;
    assert!(&d[..4] == b"RIFF" && &d[8..12] == b"AVI " && word(4) + 8 == d.len());
    let movi = d.windows(4).position(|w| w == b"movi").unwrap();
    let end = movi - 4 + word(movi - 4) + 4;
    let mut film = Avi {
        pictures: vec![],
        sound: vec![],
        picture_us: word(32) as u32,
    };
    let mut parts = vec![];
    let mut at = movi + 4;
    while at < end {
        let (kind, length) = (&d[at..at + 4], word(at + 4));
        let data = &d[at + 8..at + 8 + length];
        parts.push((kind, at - movi, length));
        match kind {
            b"00dc" => film.pictures.push(data.to_vec()),
            b"01wb" => film
                .sound
                .extend(data.chunks(2).map(|s| i16::from_le_bytes([s[0], s[1]]))),
            _ => panic!("{kind:?}"),
        }
        at += 8 + length + (length & 1);
    }
    assert!(at == end && &d[end..end + 4] == b"idx1" && word(end + 4) == 16 * parts.len());
    let index = d[end + 8..].chunks(16);
    for ((kind, at, length), entry) in parts.into_iter().zip(index) {
        let word = |at: usize| u32::from_le_bytes(entry[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!((&entry[..4], word(8), word(12)), (kind, at, length));
    }
    film
}

#[test]
fn a_video_with_sound() {
    let mut f = Firmware::with(Some(card(&[("VIDEO/MOV00006.AVI", b"another")])), false, 0);
    f.set_date("2027-08-09T10:11:12");
    f.run(700);
    f.press(&[RIGHT, OK]);
    f.run(1500);
    f.picture("video-live");
    shows_the_scene(&f, (0, 0), (320, 240));
    f.press(&[SHUTTER]);
    f.run(3100);
    f.picture("video-records");
    shows_the_scene(&f, (0, 0), (320, 240));
    let shown = f.rate();
    f.press(&[SHUTTER]);
    f.run(500);
    f.picture("video-kept");
    f.run(2000);
    let said = f.0.said();
    println!("{said}\n{shown} pictures on the screen in a second while it records");
    assert!(shown >= 8 && said.contains(" 0 sound samples lost"));
    // The power key ends the next one
    f.press(&[OK]);
    f.run(1500);
    f.power(200);
    f.run(1000);
    f.picture("video-left");
    let lines = |f: &Firmware| f.0.m.bus.per.scaler[1].last_camera_line;
    let last = lines(&f);
    f.run(300);
    assert_eq!(lines(&f), last);

    let mut after = f.0.card().to_vec();
    let on_it = files(&mut after);
    assert_eq!(read(&on_it, "VIDEO/MOV00006.AVI"), b"another");
    let folder = on_it.root_dir().open_dir("VIDEO").unwrap();
    let all: Vec<_> = folder.iter().map(|e| e.unwrap()).filter(|e| e.is_file()).collect();
    let names: Vec<_> = all.iter().map(|e| e.file_name()).collect();
    assert_eq!(names, ["MOV00006.AVI", "MOV00007.AVI", "MOV00008.AVI"]);
    let time = all[1].modified();
    assert_eq!(
        (time.date.year, time.date.month, time.date.day, time.time.hour),
        (2027, 8, 9, 10)
    );
    for (name, seconds) in [("MOV00007.AVI", 4.4), ("MOV00008.AVI", 1.8)] {
        let d = read(&on_it, &format!("VIDEO/{name}"));
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
        std::fs::write(out.join(name), &d).unwrap();
        let film = avi(&d);
        let sound = film.sound.len() as f64 / 16000.0;
        let pictures = film.pictures.len() as f64 * film.picture_us as f64 / 1e6;
        println!(
            "{name}: {} pictures, {pictures:.2} s, sound {sound:.2} s, {} KiB",
            film.pictures.len(),
            d.len() >> 10
        );
        assert!((sound - seconds).abs() < 0.4 && (pictures - sound).abs() < 0.1);
        assert!(film.pictures.iter().all(|p| jpeg_size(p) == (960, 720)));
        assert!(film.pictures.len() as f64 > 15.0 * sound);
        // The emulator's room has a tone of 1000 Hz
        let middle = &film.sound[4000..film.sound.len() - 4000];
        let hz = frequency(middle, 16000.0);
        assert!(
            (hz - 1000.0).abs() < 5.0 && amplitude(middle, 1000.0, 16000.0) > 100.0,
            "{hz}"
        );
    }
    drop((all, folder));
    drop(on_it);

    // The stock firmware's Album plays the last one, with its sound
    let m = stock_with(after, &[RIGHT, RIGHT, OK, RIGHT, OK]);
    let mut stock = Firmware(Camera { m });
    stock.picture("video-in-the-stock-album");
    stock.0.m.take_sound();
    stock.press(&[OK]);
    stock.run(700);
    stock.picture("video-played-by-the-stock-album");
    let rate = stock.0.m.bus.per.sound_rate().unwrap() as f64;
    let sound = stock.0.m.take_sound();
    // The tone of the room, and not the key's
    let played = &sound[sound.len() / 2..];
    assert!(amplitude(played, 1000.0, rate) > 100.0, "{rate} Hz");
}

/// Photos and videos of all that the sensor gives, as the settings say
#[test]
fn the_whole_picture() {
    let mut f = Firmware::with_settings(Some(card(&[])), "photo=1280x720\r\nvideo=1280x720\r\n");
    f.press(&[LEFT, LEFT, OK, RIGHT, OK]);
    f.picture("whole-setting");
    f.power(200);
    f.power(200);
    f.press(&[SHUTTER]);
    f.run(1500);
    f.picture("whole-camera");
    let plain = f.rate();
    f.press(&[SHUTTER]);
    f.run(2000);
    f.hold(RIGHT, 700);
    f.run(300);
    f.picture("whole-camera-zoom");
    f.press(&[SHUTTER]);
    f.run(2500);
    f.power(200);
    f.press(&[RIGHT, RIGHT, RIGHT, OK]);
    f.run(1500);
    f.picture("whole-video");
    f.press(&[SHUTTER]);
    f.run(3000);
    f.picture("whole-video-records");
    f.press(&[SHUTTER]);
    f.run(2500);
    f.power(200);
    let said = f.0.said();
    println!("{plain} live pictures in a second\n{said}");
    assert!(plain >= 25 && said.contains(" 0 sound samples lost"));
    // Our album
    f.press(&[RIGHT, OK, OK]);
    f.run(800);
    f.picture("whole-album-zoom");
    f.press(&[LEFT]);
    f.run(800);
    f.picture("whole-album");
    f.power(200);
    f.press(&[RIGHT, OK]);
    f.run(800);
    f.press(&[OK]);
    f.run(500);
    let shown = f.rate();
    f.picture("whole-album-video");
    println!("{shown} pictures a second of the video in the album");
    assert!(shown >= 15);

    let mut after = f.0.card().to_vec();
    let on_it = files(&mut after);
    assert_eq!(jpeg_size(&read(&on_it, "PHOTO/PHO00000.JPG")), (1280, 720));
    assert_eq!(jpeg_size(&read(&on_it, "PHOTO/PHO00001.JPG")), (848, 480));
    let film = avi(&read(&on_it, "VIDEO/MOV00000.AVI"));
    assert!(film.pictures.iter().all(|p| jpeg_size(p) == (1280, 720)));
    let seconds = film.sound.len() as f64 / 16000.0;
    println!("{} pictures in {seconds:.2} s", film.pictures.len());
    assert!(film.pictures.len() as f64 > 15.0 * seconds);
    drop(on_it);
    // The stock firmware shows them too
    let mut m = stock_with(after, &[RIGHT, RIGHT, OK, OK]);
    m.run_for(1.0);
    let mut stock = Firmware(Camera { m });
    stock.picture("whole-stock-photo");
    stock_keys(&mut stock.0.m, &[LEFT]);
    stock.picture("whole-stock-photo-2");
    stock_home(&mut stock.0.m);
    stock_keys(&mut stock.0.m, &[RIGHT, OK, OK]);
    stock.picture("whole-stock-video");
}

/// With the loop recording on, in French
#[test]
fn a_video_loop() {
    let mut f = Firmware::with_settings(Some(card(&[])), "language=fr\r\nloop=3\r\n");
    f.press(&[RIGHT, OK]);
    f.run(1500);
    f.press(&[SHUTTER]);
    f.run(1700);
    f.picture("video-loop");
}

/// What stops a video: no card, and a card that is full
#[test]
fn a_video_that_cannot_be_kept() {
    let mut f = Firmware::app();
    f.press(&[RIGHT, OK]);
    f.run(1500);
    f.press(&[SHUTTER]);
    f.run(300);
    f.picture("video-no-card");
    let mut nearly = empty_card(40, fatfs::FatType::Fat32);
    let free = files(&mut nearly).stats().unwrap().free_clusters() as usize * 512;
    fill(&mut nearly, &[("big", &vec![0; free - (17 << 20)])]);
    f.0.m.bus.per.sdc.card = Some(h92emu::periph::sdc::Card::new(nearly));
    f.run(3000);
    f.press(&[SHUTTER]);
    for _ in 0..60 {
        f.run(1000);
        if f.0.said().contains("sound samples lost") {
            break;
        }
    }
    f.run(300);
    f.picture("video-full");
    let mut after = f.0.card().to_vec();
    let film = avi(&read(&files(&mut after), "VIDEO/MOV00000.AVI"));
    println!("{} pictures until the card was full", film.pictures.len());
    assert!(film.pictures.len() > 30);
}

/// A photo with a star and a video, all made by the stock firmware, on a card of 2 GiB
#[test]
fn the_album_with_the_stock_firmwares_files() {
    let empty = h92emu::cardimage::with_files(&[]).unwrap();
    let mut m = stock_with(empty, &[OK]);
    m.run_for(3.0);
    stock_keys(&mut m, &[SHUTTER]);
    m.run_for(3.0);
    stock_home(&mut m);
    stock_keys(&mut m, &[RIGHT, OK]);
    m.run_for(3.0);
    stock_keys(&mut m, &[SHUTTER]);
    m.run_for(3.5);
    stock_keys(&mut m, &[SHUTTER]);
    m.run_for(2.0);
    stock_home(&mut m);
    // Album, My photos, the photo's star
    stock_keys(&mut m, &[RIGHT, OK, OK, OK]);
    let mut stock = Firmware(Camera { m });
    stock.picture("album-stock-star");
    stock_home(&mut stock.0.m);
    stock_home(&mut stock.0.m);
    let mut after = stock.0.card().to_vec();
    let list = read(&files(&mut after), "SYSTEM/forva.bat");
    println!("the stock firmware's list: {list:x?}");

    let mut f = Firmware::with(Some(after), false, 0);
    f.run(700);
    f.press(&[RIGHT, RIGHT, OK]);
    f.run(200);
    f.picture("album-menu");
    f.press(&[OK]);
    f.run(800);
    f.picture("album-photo");
    shows_the_scene(&f, (0, 0), (320, 240));
    f.run(3500);
    f.picture("album-photo-alone");
    f.power(200);
    f.press(&[RIGHT, OK]);
    f.run(800);
    f.picture("album-video");
    f.0.m.take_sound();
    f.press(&[OK]);
    f.run(1000);
    f.picture("album-plays");
    shows_the_scene(&f, (0, 0), (320, 240));
    let shown = f.rate();
    let rate = f.0.m.bus.per.sound_rate().unwrap() as f64;
    let sound = f.0.m.take_sound();
    let loud = amplitude(&sound[sound.len() / 2..], 1000.0, rate);
    println!("{shown} pictures a second, sound {loud}");
    assert!(shown >= 25 && loud > 100.0);
    f.press(&[OK]);
    f.picture("album-paused");
    f.0.m.take_sound();
    f.run(500);
    let quiet = f.0.m.take_sound();
    assert!(quiet[quiet.len() / 2..].iter().all(|s| *s == 0));
    f.press(&[OK]);
    f.run(6000);
    f.picture("album-video-over");
    f.power(200);
    f.press(&[RIGHT, OK]);
    f.run(800);
    f.picture("album-favourite");
    shows_the_scene(&f, (0, 0), (320, 240));
    // Off and on again: the stock firmware finds the list as it was
    f.press(&[OK]);
    f.picture("album-no-star");
    let mut now = f.0.card().to_vec();
    assert_eq!(read(&files(&mut now), "SYSTEM/forva.bat"), b"");
    f.press(&[OK]);
    let mut now = f.0.card().to_vec();
    assert_eq!(read(&files(&mut now), "SYSTEM/forva.bat"), list);
    println!("{}", f.0.said());
    let m = stock_with(now, &[RIGHT, RIGHT, OK, RIGHT, RIGHT, RIGHT, OK]);
    Firmware(Camera { m }).picture("album-favourite-in-the-stock-album");
}

/// Files that are not the camera's own, the slide show, and deletion
#[test]
fn the_album_with_other_files() {
    let mut f = Firmware::with(Some(card(&[])), false, 0);
    f.run(700);
    f.press(&[SHUTTER]);
    f.run(1500);
    for _ in 0..3 {
        f.press(&[SHUTTER]);
        f.run(2000);
        f.press(&[RIGHT]);
    }
    let mut after = f.0.card().to_vec();
    let on_it = files(&mut after);
    let mut bad = on_it.root_dir().create_file("PHOTO/PHO00003.JPG").unwrap();
    std::io::Write::write_all(&mut bad, b"no photo").unwrap();
    drop(bad);
    drop(on_it);
    let mut f = Firmware::with(Some(after), false, 0);
    f.run(700);
    f.press(&[RIGHT, RIGHT, OK, OK]);
    f.run(500);
    f.picture("album-unreadable");
    f.press(&[LEFT]);
    f.run(500);
    let third = f.picture("album-third");
    f.press(&[OK]);
    f.picture("album-star");
    f.hold(OK, 1200);
    f.picture("album-question");
    f.press(&[LEFT, OK]);
    f.run(500);
    assert!(f.picture("album-deleted") != third);
    f.press(&[LEFT, SHUTTER]);
    f.run(1000);
    let first = f.picture("album-show-1");
    // Past the one that cannot be shown
    f.run(5400);
    assert!(f.picture("album-show-2") != first);
    f.run(5000);
    assert!(f.picture("album-show-3") == first);
    let mut after = f.0.card().to_vec();
    let on_it = files(&mut after);
    let folder = on_it.root_dir().open_dir("PHOTO").unwrap();
    let names: Vec<_> = folder
        .iter()
        .map(|e| e.unwrap())
        .filter(|e| e.is_file())
        .map(|e| e.file_name())
        .collect();
    println!("{}", f.0.said());
    assert_eq!(names, ["PHO00000.JPG", "PHO00001.JPG", "PHO00003.JPG"]);
    assert_eq!(read(&on_it, "SYSTEM/forva.bat"), b"");
}

/// The largest photo that the stock firmware takes, 8000 x 6000 pixels
#[test]
fn the_album_with_a_photo_of_48m() {
    let empty = h92emu::cardimage::with_files(&[]).unwrap();
    let mut m = stock_with(empty, &[RIGHT, RIGHT, RIGHT, RIGHT, RIGHT, OK]);
    stock_keys(&mut m, &[RIGHT, RIGHT, RIGHT, RIGHT, RIGHT, OK]);
    stock_keys(&mut m, &[RIGHT; 8]);
    stock_keys(&mut m, &[OK]);
    stock_home(&mut m);
    stock_keys(&mut m, &[RIGHT, OK]);
    m.run_for(2.0);
    stock_keys(&mut m, &[SHUTTER]);
    m.run_for(3.0);
    let stock = Firmware(Camera { m });
    let mut after = stock.0.card().to_vec();
    let photo = read(&files(&mut after), "PHOTO/PHO00000.JPG");
    println!("{:?}, {} KiB", jpeg_size(&photo), photo.len() >> 10);
    let mut f = Firmware::with(Some(after), false, 0);
    f.run(700);
    f.press(&[RIGHT, RIGHT, OK, OK]);
    f.run(4000);
    f.picture("album-48m");
    println!("{}", f.0.said());
    shows_the_scene(&f, (0, 0), (320, 240));
}

fn mp3(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/mp3/{name}.mp3", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
/// `times` times the sound of 0.6 s, without the first frame, which tells the length
fn song(times: usize) -> Vec<u8> {
    let sound = mp3("44k-stereo");
    let first = mp3::Header::new(*sound.first_chunk().unwrap()).unwrap().bytes;
    sound[first..].repeat(times)
}
/// Decoded here, for one loudspeaker
fn decoded(song: &[u8]) -> Vec<i16> {
    let (mut decoder, mut out) = (mp3::Decoder::new(), [0; 2304]);
    let (mut at, mut all) = (0, vec![]);
    while let Some(header) = song
        .get(at..at + 4)
        .and_then(|f| mp3::Header::new(f.try_into().unwrap()))
    {
        decoder.frame(&song[at..], &mut out).unwrap();
        all.extend(
            out.as_chunks::<2>()
                .0
                .iter()
                .map(|[l, r]| ((*l as i32 + *r as i32) >> 1) as i16),
        );
        at += header.bytes;
    }
    all
}

/// Every sample of a song reaches the output as the decoder on the computer gives it
#[test]
fn music() {
    let long = song(20);
    let on_it = [
        ("MP3/02 Un titre bien trop long pour l'écran.mp3", &long[..]),
        ("MP3/01 Été.mp3", &long),
        ("MP3/03 Broken.mp3", b"no song"),
        ("MP3/04 Varies.mp3", &mp3("48k-joint-vbr")),
        ("MP3/05 Tags.mp3", &mp3("16k-mono-tags")),
        ("MP3/06 Low.mp3", &mp3("8k-mono")),
        ("STORY/The fox.mp3", &long),
    ];
    let mut f = Firmware::with(Some(card(&on_it)), false, 0);
    f.run(700);
    f.press(&[RIGHT, RIGHT, RIGHT, OK]);
    f.run(300);
    f.picture("music-list");
    f.0.m.take_sound();
    f.press(&[OK]);
    // The emulator keeps less than a second
    let mut sound = vec![];
    for _ in 0..12 {
        f.run(250);
        sound.extend(f.0.m.take_sound());
    }
    f.picture("music-plays");
    // The timer's nearest
    let near = |rate: u64, wanted: u64| rate.abs_diff(wanted) < wanted / 200;
    assert!(near(f.0.m.bus.per.sound_rate().unwrap(), 44_100));
    let expected = decoded(&long);
    // From a moment at which the click of the key and the rise of the volume are over
    let (from, count) = (22_050, 44_100);
    let start = expected[from..from + 64].to_vec();
    let at = sound
        .windows(64)
        .position(|w| w == start)
        .expect("the song is not heard");
    assert!(sound[at..at + count] == expected[from..from + count]);

    f.press(&[OK]);
    f.picture("music-paused");
    f.run(300);
    f.0.m.take_sound();
    f.run(500);
    assert!(f.0.m.take_sound().iter().all(|s| *s == 0));
    f.press(&[OK]);
    f.press(&[RIGHT]);
    f.run(1000);
    f.picture("music-long-title");
    f.press(&[RIGHT]);
    f.run(300);
    f.picture("music-broken");
    // By itself through the short ones, each at its rate
    let mut rates = vec![];
    for _ in 0..80 {
        f.run(100);
        rates.extend(f.0.m.bus.per.sound_rate());
    }
    rates.dedup();
    println!("{rates:?}\n{}", f.0.said());
    let last = &rates[rates.len() - 3..];
    assert!(last.iter().zip([48_000, 16_000, 44_100]).all(|(r, w)| near(*r, w)));
    f.picture("music-story");
    f.power(200);
    f.picture("music-list-after");
    f.0.m.bus.per.sdc.card = Some(h92emu::periph::sdc::Card::new(card(&[])));
    f.power(200);
    f.press(&[OK]);
    f.run(500);
    let mut f = Firmware::with(Some(card(&[])), false, 0);
    f.run(700);
    f.press(&[RIGHT, RIGHT, RIGHT, OK]);
    f.run(300);
    f.picture("music-none");
}

/// What the system's own checker says of the card's partition, where there is one (macOS): all is well.
fn sound(card: &[u8], name: &str) {
    use std::io::{Seek, SeekFrom, Write};
    let tool = "/sbin/fsck_msdos";
    if !std::path::Path::new(tool).exists() {
        return;
    }
    let word = |at: usize| u32::from_le_bytes(card[at..at + 4].try_into().unwrap()) as u64 * 512;
    let path = std::env::temp_dir().join(format!("sdk-tests-{}-{name}", std::process::id()));
    let mut file = std::fs::File::create(&path).unwrap();
    // The rest is zeros, which take no room
    file.set_len(word(458)).unwrap();
    for (i, part) in card[word(454) as usize..].chunks(1 << 16).enumerate() {
        if part.iter().any(|b| *b != 0) {
            file.seek(SeekFrom::Start((i as u64) << 16)).unwrap();
            file.write_all(part).unwrap();
        }
    }
    drop(file);
    let out = std::process::Command::new(tool).arg("-n").arg(&path).output().unwrap();
    std::fs::remove_file(&path).unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    println!("{name}: {text}");
    assert!(out.status.success() && text.contains("Phase 3") && !text.contains("? no"));
}
/// Cards of 2 GiB (FAT16, with files on it), 8 GiB (nothing that can be read) and 32 GiB: made empty by our firmware, used by
/// it and by the stock firmware, and checked after each
#[test]
fn formatting_a_card() {
    use h92emu::periph::sdc::Card;
    const TO_FORMAT: [u32; 7] = [LEFT, LEFT, OK, LEFT, LEFT, LEFT, OK];
    let full = h92emu::cardimage::with_files(&[("MP3/A.MP3".into(), song(1))]).unwrap();
    for (gib, before) in [
        (2, full),
        (8, h92_app_tests::noise(3 << 20, 1)),
        (32, h92_app_tests::noise(40 << 20, 2)),
    ] {
        let sized = |data: Vec<u8>| {
            let mut card = Card::new(data);
            card.size = gib << 30;
            card
        };
        let mut f = Firmware::with(Some(before.clone()), false, 0);
        f.0.m.bus.per.sdc.card = Some(sized(before.clone()));
        f.run(700);
        f.press(&TO_FORMAT);
        f.picture("format-question");
        f.press(&[OK]);
        f.press(&[OK, LEFT, RIGHT, OK]);
        assert!(f.0.card() == before, "{gib} GiB: written without a yes");
        f.press(&[OK, LEFT]);
        f.picture("format-yes");
        let shown = f.0.m.bus.screen.count;
        f.0.m.hold(Some(OK));
        while f.0.m.bus.screen.count == shown {
            f.run(1);
        }
        f.picture("format-goes-on");
        let mut ms = 0;
        // It then leaves the page
        let page = f.0.m.bus.screen.count;
        while f.0.m.bus.screen.count == page {
            f.run(50);
            ms += 50;
            assert!(ms < 20_000, "{gib} GiB: {}", f.0.said());
        }
        f.0.m.hold(None);
        f.run(300);
        f.picture("format-done");
        sound(f.0.card(), &format!("{gib}-empty"));
        f.power(200);
        f.press(&[SHUTTER]);
        f.run(1500);
        f.press(&[SHUTTER]);
        f.run(1500);
        let used = f.0.card().to_vec();
        sound(&used, &format!("{gib}-ours"));

        // Our photo in the stock firmware's album, then one of its own
        let mut m = stock_with_card(sized(used), &[]);
        m.run_for(2.0);
        stock_keys(&mut m, &[RIGHT, RIGHT, OK, OK]);
        m.run_for(1.0);
        let stock = Firmware(Camera { m });
        stock.picture(&format!("format-stock-{gib}"));
        let mut m = stock.0.m;
        stock_home(&mut m);
        stock_home(&mut m);
        stock_home(&mut m);
        stock_keys(&mut m, &[LEFT, LEFT, OK]);
        m.run_for(2.0);
        stock_keys(&mut m, &[SHUTTER]);
        m.run_for(3.0);
        let stock = Firmware(Camera { m });
        stock.picture(&format!("format-stock-camera-{gib}"));
        let after = stock.0.card().to_vec();
        sound(&after, &format!("{gib}-stock"));
        let mut f = Firmware::with(Some(after.clone()), false, 0);
        f.0.m.bus.per.sdc.card = Some(sized(after));
        f.run(700);
        f.press(&[RIGHT, RIGHT, OK, OK]);
        f.run(1000);
        f.picture(&format!("format-ours-{gib}"));
        shows_the_scene(&f, (0, 0), (320, 240));
    }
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
