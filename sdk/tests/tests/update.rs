//! Our firmware puts a new version from the card into the emulator's flash, from the chip's reset on. Pictures go to
//! `sdk/target/pictures`.
use h92_app_tests::{built, dump};
use h92emu::machine::{Machine, Stop};

#[path = "common/flash.rs"]
mod flash;
use flash::{SLOTS, firmware, image, made_as, target};

const PROJECTOR: u32 = 2;
const LEFT: u32 = 7;
const OK: u32 = 1;
const SECTOR: usize = 0x1000;
const SLOT: usize = 0x30_0000;
/// Of what the firmware is built with, filled up as it is in the program
const NOW: &str = "0.1.0";

fn padded(version: &str) -> [u8; 16] {
    let mut v = [0; 16];
    v[..version.len()].copy_from_slice(version.as_bytes());
    v
}
/// The file for the card: this same firmware, but for the version that it says it is
fn update(version: &str) -> Vec<u8> {
    let mut elf = std::fs::read(firmware()).unwrap();
    let places: Vec<_> = (0..elf.len() - 16).filter(|&i| elf[i..i + 16] == padded(NOW)).collect();
    assert_eq!(places.len(), 1);
    elf[places[0]..][..16].copy_from_slice(&padded(version));
    let changed = target(&format!("../version-{version}.elf"));
    std::fs::write(&changed, elf).unwrap();
    made_as(&format!("update-{version}"), "update", &[], Some(changed))
}

struct Camera(Machine);
impl Camera {
    fn on(flash: Vec<u8>, file: Option<Vec<u8>>, button: Option<u32>) -> Camera {
        let mut m = Machine::from_reset(dump("bootrom.bin"), flash);
        m.bus.per.uart.echo = false;
        m.bus.per.flash.timed = true;
        let mut files = vec![("SYSTEM/OTHER.TXT".to_string(), b"-".to_vec())];
        files.extend(file.map(|f| ("SYSTEM/H92.UPD".to_string(), f)));
        m.insert_card(&files).unwrap();
        m.power_button(true);
        m.hold(button);
        let mut c = Camera(m);
        c.run(1.5);
        c.0.hold(None);
        c.0.power_button(false);
        c.run(1.0);
        c
    }
    fn run(&mut self, seconds: f64) {
        assert_eq!(self.0.run_for(seconds), Stop::Limit, "{}", self.0.serial());
    }
    fn press(&mut self, buttons: &[u32]) {
        for button in buttons {
            self.0.hold(Some(*button));
            self.run(0.08);
            self.0.hold(None);
            self.run(0.2);
        }
    }
    fn picture(&self, name: &str) {
        std::fs::write(target(&format!("update-{name}.ppm")), self.0.bus.screen.ppm()).unwrap();
    }
    fn flash(&self) -> &[u8] {
        &self.0.bus.per.flash.data
    }
    fn changes(&self) -> (u32, u32) {
        (self.0.bus.per.flash.erases, self.0.bus.per.flash.programs)
    }
    /// The version of the program in the memory
    fn runs(&self) -> String {
        let place = image()[SLOTS[0] + 0x100..].windows(16).position(|w| w == padded(NOW));
        let v = &self.0.bus.sdram[place.unwrap()..][..16];
        String::from_utf8(v.to_vec()).unwrap().trim_end_matches('\0').into()
    }
    /// Settings, then the row Update, and its question if there is one
    fn ask(&mut self) {
        self.press(&[LEFT, LEFT, OK, LEFT, LEFT, LEFT, LEFT]);
        self.picture("row");
        self.press(&[OK]);
        self.run(3.0);
    }
    /// The answer yes, up to the first change of the flash
    fn start(&mut self) {
        self.press(&[LEFT]);
        self.picture("yes");
        self.0.hold(Some(OK));
        while self.changes() == (0, 0) {
            self.run(0.001);
        }
        self.0.hold(None);
    }
    /// Until the screen has said that it is done
    fn finish(&mut self) {
        let mut before = (0, 0);
        while self.changes() != before {
            before = self.changes();
            self.run(1.0);
        }
    }
}

#[test]
fn a_new_version() {
    let mut old = image();
    // The settings: an update does not touch them
    old[0x70_0000..0x70_2000].fill(0x5A);
    let mut c = Camera::on(old.clone(), Some(update("0.2.0")), None);
    c.ask();
    c.picture("question");
    c.start();
    let sectors = (update("0.2.0").len() - 64 + 0x100).div_ceil(SECTOR) as u32;
    let mut ms = 0;
    let mut until = |c: &mut Camera, erases| {
        while c.changes().0 < erases {
            c.run(0.01);
            ms += 10;
        }
    };
    until(&mut c, sectors / 2);
    c.picture("half-way");
    until(&mut c, sectors);
    println!("{ms} ms for {sectors} sectors");
    c.finish();
    c.picture("done");
    assert_eq!(c.changes().0, sectors);
    let f = &c.0.bus.per.flash;
    assert_eq!((f.unknown.as_slice(), f.too_early, f.window_too_early), (&[][..], 0, 0));
    // The other version, the header, the settings and the first stage are as before
    let new = c.flash().to_vec();
    assert!(new[..SLOTS[1]] == old[..SLOTS[1]] && new[SLOTS[1] + SLOT..] == old[SLOTS[1] + SLOT..]);

    let mut c = Camera::on(new.clone(), None, None);
    assert_eq!(c.runs(), "0.2.0");
    c.press(&[LEFT, LEFT, OK, LEFT, OK]);
    c.picture("about");
    // The button brings the one before
    let mut c = Camera::on(new.clone(), Some(update("0.3.0")), Some(PROJECTOR));
    assert_eq!(c.runs(), NOW);
    // An update from there takes the place of the one that was not wanted
    c.ask();
    c.start();
    c.finish();
    let third = c.flash().to_vec();
    assert!(third[..SLOTS[1]] == old[..SLOTS[1]]);
    assert_eq!(Camera::on(third.clone(), None, None).runs(), "0.3.0");
    // And one from the newest that of the older
    let mut c = Camera::on(third.clone(), Some(update("0.4.0")), None);
    c.ask();
    c.start();
    c.finish();
    let fourth = c.flash().to_vec();
    assert!(fourth[SLOTS[1]..] == third[SLOTS[1]..] && fourth[..SLOTS[0]] == third[..SLOTS[0]]);
    assert_eq!(Camera::on(fourth.clone(), None, None).runs(), "0.4.0");
    assert_eq!(Camera::on(fourth, None, Some(PROJECTOR)).runs(), "0.3.0");
}

/// The power is lost: the camera then starts with the version before, and can be updated again.
#[test]
fn interrupted() {
    let file = update("0.2.0");
    let mut c = Camera::on(image(), Some(file.clone()), None);
    c.ask();
    c.start();
    let sectors = (file.len() - 64 + 0x100).div_ceil(SECTOR) as u32;
    let mut cuts = vec![("the record is gone", c.flash().to_vec())];
    let mut cut = |c: &Camera, what| cuts.push((what, c.flash().to_vec()));
    while c.changes().1 == 0 {
        c.run(0.0002);
    }
    cut(&c, "the first page");
    for (n, what) in [
        (2, "the second sector"),
        (sectors / 2, "half-way"),
        (sectors, "the last sector"),
    ] {
        while c.changes().0 < n {
            c.run(0.0002);
        }
        cut(&c, what);
    }
    // The program is whole, its record not there
    let program = &file[64..];
    while &c.flash()[SLOTS[1] + 0x100..][..program.len()] != program {
        c.run(0.0002);
    }
    assert!(c.flash()[SLOTS[1]..][..24].iter().all(|b| *b == 0xFF));
    cut(&c, "before the record");
    c.finish();
    let done = c.flash().to_vec();
    // Of the record, only some bytes
    let mut torn = done.clone();
    torn[SLOTS[1] + 10..SLOTS[1] + 24].fill(0xFF);
    cuts.push(("half of the record", torn));
    for (what, flash) in &cuts {
        for button in [None, Some(PROJECTOR)] {
            assert_eq!(Camera::on(flash.clone(), None, button).runs(), NOW, "{what}");
        }
    }
    assert_eq!(Camera::on(done, None, None).runs(), "0.2.0");
    let mut c = Camera::on(cuts[3].1.clone(), Some(file), None);
    c.ask();
    c.start();
    c.finish();
    assert_eq!(Camera::on(c.flash().to_vec(), None, None).runs(), "0.2.0");
}

/// The chip does not keep a byte: no record, and the version before starts.
#[test]
fn a_bad_flash() {
    let mut c = Camera::on(image(), Some(update("0.2.0")), None);
    c.0.bus.per.flash.broken = Some(SLOTS[1] + 0x3_0123);
    c.ask();
    c.start();
    c.finish();
    c.picture("fails");
    assert!(c.flash()[SLOTS[1]..][..24].iter().all(|b| *b == 0xFF));
    assert_eq!(Camera::on(c.flash().to_vec(), None, None).runs(), NOW);
}

#[test]
fn nothing_is_written() {
    let good = update("0.2.0");
    let changed = |at: usize| {
        let mut f = good.clone();
        f[at] ^= 1;
        f
    };
    for (name, file) in [
        ("none", None),
        ("header-damaged", Some(changed(36))),
        ("damaged", Some(changed(0x4_0000))),
        ("cut-short", Some(good[..0x4_0000].to_vec())),
        (
            "foreign",
            Some(b"something else, but long enough for a header, which has 64 bytes".to_vec()),
        ),
    ] {
        let mut c = Camera::on(image(), file, None);
        c.press(&[LEFT, LEFT, OK, LEFT, LEFT, LEFT, LEFT, OK]);
        for _ in 0..40 {
            c.run(0.1);
            if c.0
                .bus
                .screen
                .rgb()
                .chunks(3)
                .filter(|p| p.iter().all(|v| *v > 240))
                .count()
                > 5000
            {
                break;
            }
        }
        c.picture(name);
        // Were there a question, this would be the yes
        c.press(&[LEFT, OK]);
        c.run(1.0);
        assert_eq!(c.changes(), (0, 0), "{name}");
    }
    // No; the power button; a low battery, without a cable
    let mut c = Camera::on(image(), Some(good.clone()), None);
    c.ask();
    c.press(&[OK]);
    c.run(1.0);
    assert_eq!(c.changes(), (0, 0));
    c.0.bus.per.adc.battery = 460;
    c.run(4.0);
    c.press(&[OK]);
    c.run(3.0);
    c.press(&[LEFT, OK]);
    c.picture("battery");
    c.run(1.0);
    assert_eq!(c.changes(), (0, 0));

    // Started from a computer, with the stock firmware in the flash
    let elf = std::fs::read(built("firmware", "--bin", "firmware")).unwrap();
    let mut m = Machine::app(dump("bootrom.bin"), dump("flash.bin"), &elf).unwrap();
    m.insert_card(&[("SYSTEM/H92.UPD".into(), good)]).unwrap();
    m.power_button(false);
    let mut c = Camera(m);
    c.run(0.7);
    c.press(&[LEFT, LEFT, OK, LEFT, LEFT, LEFT, LEFT, OK]);
    c.picture("from-a-computer");
    c.press(&[LEFT, OK]);
    c.run(1.0);
    assert_eq!(c.changes(), (0, 0));
    assert!(c.flash() == dump("flash.bin"));
}
