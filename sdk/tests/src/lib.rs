//! Runs an example app or a game in the emulator, for the tests in `tests/`.
mod camera;
mod silence;
pub use camera::*;
pub use silence::*;

use h92emu::image;
use h92emu::machine::{Machine, Stop};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;

fn sdk() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Builds what `options` say, in `sdk/target`.
fn cargo_build(options: &[&str]) {
    let mut cargo = Command::new("cargo");
    cargo.current_dir(sdk()).args(["build", "--release", "--quiet"]);
    cargo.args(["--target-dir", "target"]).args(options);
    // The settings of the tests' own build are not for the apps; `rust-toolchain.toml` chooses for both
    for name in [
        "CARGO_BUILD_TARGET",
        "CARGO_TARGET_DIR",
        "RUSTFLAGS",
        "RUSTC",
        "RUSTDOC",
    ] {
        cargo.env_remove(name);
    }
    assert!(cargo.status().expect("cargo runs").success());
}

/// The ELF file of an example.
pub fn elf(example: &str) -> Vec<u8> {
    static BUILT: Once = Once::new();
    BUILT.call_once(|| cargo_build(&["--examples"]));
    let examples = "target/armv4t-none-eabi/release/examples";
    std::fs::read(sdk().join(examples).join(example)).unwrap()
}
/// Makes the ELF file of an app in C; `source` is its path from the folder `h92-c`.
fn c_elf(source: &str) -> Vec<u8> {
    let c = sdk().join("h92-c");
    let name = Path::new(source).file_stem().unwrap().to_str().unwrap();
    // A folder of its own, away from the one of the test that runs beside it
    let out = c.join("../target/c-tests").join(name).join("app.elf");
    let done = Command::new("python3")
        .arg(c.join("build.py"))
        .arg(c.join(source))
        .args(["-Werror", "-o"])
        .arg(&out)
        .status()
        .expect("python3 runs");
    assert!(done.success(), "{source} does not build");
    std::fs::read(out).unwrap()
}
pub fn dump(name: &str) -> Vec<u8> {
    std::fs::read(sdk().join("../dumps").join(name)).unwrap()
}
/// Fails if a program has used a peripheral in a way that the emulator lets pass and the camera does not.
pub fn no_mistake(m: &Machine) {
    if let Some(mistake) = &m.bus.per.dma.mistake {
        panic!("{mistake}; after:\n{}", m.serial());
    }
}

/// The camera, reset, with the stock firmware. Without its flash chip's own numbers the firmware takes itself for a copy,
/// and leaves out one sound in four, by a random number: the start-up sound too, and so its start is shorter.
pub fn stock_firmware() -> Machine {
    let mut m = Machine::from_reset(dump("bootrom.bin"), dump("flash.bin"));
    m.bus.per.flash.set_identity(&dump("flash-identity.bin")).unwrap();
    m
}

pub struct App {
    pub m: Machine,
    /// Sound samples since the app started
    pub sound: Vec<i16>,
}

impl App {
    /// The example on a chip just switched on.
    pub fn cold(example: &str) -> App {
        App::on_chip(&elf(example))
    }
    /// An app in C, by the path of its source from the folder `h92-c`.
    pub fn in_c(source: &str) -> App {
        App::on_chip(&c_elf(source))
    }
    /// An app in C, with this memory card.
    pub fn in_c_with_card(source: &str, card: Vec<u8>) -> App {
        let mut app = App::in_c(source);
        app.m.bus.per.sdc.card = Some(h92emu::periph::sdc::Card::new(card));
        app
    }
    /// Any ELF file, as [`App::cold`].
    pub fn of(elf: &[u8]) -> App {
        App::on_chip(elf)
    }
    fn on_chip(elf: &[u8]) -> App {
        let mut m = Machine::app(dump("bootrom.bin"), dump("flash.bin"), elf).unwrap();
        m.power_button(false);
        App { m, sound: vec![] }
    }
    /// The example in the place of the stock firmware, once that has started and played its first sound.
    pub fn after_stock_firmware(example: &str) -> App {
        let elf = elf(example);
        let mut m = stock_firmware();
        m.power_button(true);
        assert_eq!(m.run_for(1.5), Stop::Limit);
        m.power_button(false);
        assert_eq!(m.run_for(4.0), Stop::Limit);
        m.take_over(&elf).unwrap();
        m.take_sound();
        m.bus.log.entries.clear();
        App { m, sound: vec![] }
    }
    /// The stock firmware alone, from the power button to its home menu, with all its accesses to registers in
    /// `log.record`.
    pub fn stock_firmware_from_the_start() -> App {
        let mut m = Machine::from_reset(dump("bootrom.bin"), dump("flash.bin"));
        m.bus.log.record = Some(vec![]);
        m.power_button(true);
        assert_eq!(m.run_for(1.5), Stop::Limit);
        m.power_button(false);
        assert_eq!(m.run_for(4.0), Stop::Limit);
        App { m, sound: vec![] }
    }
    /// Lets the camera's time pass.
    pub fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 100.0).round() as u32 {
            assert_eq!(self.m.run_for(0.01), Stop::Limit, "{}", self.m.serial());
            self.sound.extend(self.m.take_sound());
            no_mistake(&self.m);
        }
    }
    /// What was written to the sound output's registers since the app started: address and value.
    pub fn output_writes(&self) -> Vec<(u32, u32)> {
        let entries = self.m.bus.log.entries.iter();
        let writes = entries.filter(|((a, write, ..), _)| *write && (0xC00E_0000..0xC00E_0040).contains(a));
        let writes = writes.inspect(|(_, e)| assert!(!e.more_values, "values were left out: {e:?}"));
        writes
            .flat_map(|((a, ..), e)| e.values.iter().map(|v| (*a, *v)))
            .collect()
    }
    /// Holds a button, by its code in the stock firmware, for 0.1 s, and gives the sound from then on for `seconds`.
    pub fn press(&mut self, button: u32, seconds: f64) -> Vec<i16> {
        self.sound.clear();
        self.m.hold(Some(button));
        self.run(0.1);
        self.m.hold(None);
        self.run(seconds - 0.1);
        std::mem::take(&mut self.sound)
    }
}

/// The ELF file of a game, a crate of ../games with an app of the same name.
pub fn game(name: &str) -> Vec<u8> {
    cargo_build(&["-p", name]);
    std::fs::read(sdk().join("target/armv4t-none-eabi/release").join(name)).unwrap()
}

/// Starts any ELF file alone in the camera, whose ROM and flash are empty: no dumps are needed.
pub fn alone(app: &[u8]) -> Machine {
    let flash = vec![0xff; image::FLASH_SIZE];
    let mut m = Machine::app(vec![0; image::ROM_SIZE], flash, app).unwrap();
    m.power_button(false);
    m
}

/// Lets the app run; it must still be running after.
pub fn run(m: &mut Machine, seconds: f64) {
    assert_eq!(m.run_for(seconds), Stop::Limit, "{}", m.serial());
}

/// Whether two colours differ by no more than `by` in red, green and blue.
pub fn close(a: [u8; 3], b: [u8; 3], by: u8) -> bool {
    a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= by)
}

/// The content of a section of an ELF file.
pub fn section<'a>(elf: &'a [u8], name: &str) -> Option<&'a [u8]> {
    let word = |at: usize| u32::from_le_bytes(elf[at..at + 4].try_into().unwrap()) as usize;
    let half = |at: usize| u16::from_le_bytes(elf[at..at + 2].try_into().unwrap()) as usize;
    let header = |n: usize| word(0x20) + n * half(0x2E);
    let content = |n: usize| &elf[word(header(n) + 0x10)..][..word(header(n) + 0x14)];
    let names = content(half(0x32));
    let named = |n: &usize| names[word(header(*n))..].split(|b| *b == 0).next() == Some(name.as_bytes());
    (0..half(0x30)).find(named).map(content)
}

/// The address of a symbol, from the ELF file's table.
pub fn symbol(elf: &[u8], name: &str) -> u32 {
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

/// The part of a sound between its first and last sample that is not 0.
pub fn heard(samples: &[i16]) -> &[i16] {
    let from = samples.iter().position(|s| *s != 0).expect("no sound");
    let to = samples.iter().rposition(|s| *s != 0).unwrap();
    &samples[from..=to]
}

/// Frequency of a tone by its upward zero crossings.
pub fn frequency(samples: &[i16], rate: f64) -> f64 {
    let ups: Vec<usize> = (1..samples.len())
        .filter(|&i| samples[i - 1] < 0 && samples[i] >= 0)
        .collect();
    assert!(ups.len() > 2, "no tone");
    (ups.len() - 1) as f64 * rate / (ups[ups.len() - 1] - ups[0]) as f64
}

/// How much of `hz` there is: about the amplitude of a sine of that frequency.
pub fn amplitude(samples: &[i16], hz: f64, rate: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, s) in samples.iter().enumerate() {
        let a = std::f64::consts::TAU * hz * i as f64 / rate;
        re += *s as f64 * a.cos();
        im += *s as f64 * a.sin();
    }
    2.0 * f64::hypot(re, im) / samples.len() as f64
}
