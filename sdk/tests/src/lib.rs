//! Runs an example app or a game in the emulator, for the tests in `tests/`.
mod camera;
pub mod disk;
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

/// Builds what `options` say, in a folder of `sdk/target`.
fn cargo_build(folder: &str, options: &[&str]) {
    let mut cargo = Command::new("cargo");
    cargo.current_dir(sdk()).args(["build", "--release", "--quiet"]);
    cargo
        .arg("--target-dir")
        .arg(Path::new("target").join(folder))
        .args(options);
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

/// The ELF file of an example, with sound or without.
pub fn elf(example: &str, mute: bool) -> Vec<u8> {
    static BUILT: [Once; 2] = [const { Once::new() }; 2];
    let (folder, options): (_, &[&str]) = match mute {
        true => ("mute", &["--examples", "--features", "h92/mute"]),
        false => ("", &["--examples"]),
    };
    BUILT[mute as usize].call_once(|| cargo_build(folder, options));
    let examples = Path::new("target")
        .join(folder)
        .join("armv4t-none-eabi/release/examples");
    std::fs::read(sdk().join(examples).join(example)).unwrap()
}
/// Makes the ELF file of an app in C; `source` is its path from the folder `h92-c`.
fn c_elf(source: &str, mute: bool) -> Vec<u8> {
    let c = sdk().join("h92-c");
    let name = Path::new(source).file_stem().unwrap().to_str().unwrap();
    // A folder of its own, away from the one of the test that runs beside it
    let out = c
        .join("../target/c-tests")
        .join(name)
        .join(if mute { "mute.elf" } else { "app.elf" });
    let done = Command::new("python3")
        .arg(c.join("build.py"))
        .arg(c.join(source))
        .args(["-Werror", "-o"])
        .arg(&out)
        .args(mute.then_some("--mute"))
        .status()
        .expect("python3 runs");
    assert!(done.success(), "{source} does not build");
    std::fs::read(out).unwrap()
}
pub fn dump(name: &str) -> Vec<u8> {
    std::fs::read(sdk().join("../dumps").join(name)).unwrap()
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
        App::on_chip(&elf(example, false))
    }
    /// The same, built with the feature `mute`.
    pub fn muted(example: &str) -> App {
        App::on_chip(&elf(example, true))
    }
    /// An app in C, by the path of its source from the folder `h92-c`.
    pub fn in_c(source: &str) -> App {
        App::on_chip(&c_elf(source, false))
    }
    /// The same with `--mute`.
    pub fn in_c_muted(source: &str) -> App {
        App::on_chip(&c_elf(source, true))
    }
    /// An app in C, with this memory card.
    pub fn in_c_with_card(source: &str, card: Vec<u8>) -> App {
        let mut app = App::in_c(source);
        app.m.bus.per.sdc.card = Some(h92emu::periph::sdc::Card::new(card));
        app
    }
    fn on_chip(elf: &[u8]) -> App {
        let mut m = Machine::app(dump("bootrom.bin"), dump("flash.bin"), elf).unwrap();
        m.power_key(false);
        App { m, sound: vec![] }
    }
    /// The example in the place of the stock firmware, once that has started and played its first sound.
    pub fn after_stock_firmware(example: &str, mute: bool) -> App {
        let elf = elf(example, mute);
        let mut m = stock_firmware();
        m.power_key(true);
        assert_eq!(m.run_for(1.5), Stop::Limit);
        m.power_key(false);
        assert_eq!(m.run_for(4.0), Stop::Limit);
        m.take_over(&elf).unwrap();
        m.take_sound();
        m.bus.log.entries.clear();
        App { m, sound: vec![] }
    }
    /// The stock firmware alone, from the power key to its home menu, with all its accesses to registers in `log.record`.
    pub fn stock_firmware_from_the_start() -> App {
        let mut m = Machine::from_reset(dump("bootrom.bin"), dump("flash.bin"));
        m.bus.log.record = Some(vec![]);
        m.power_key(true);
        assert_eq!(m.run_for(1.5), Stop::Limit);
        m.power_key(false);
        assert_eq!(m.run_for(4.0), Stop::Limit);
        App { m, sound: vec![] }
    }
    /// Lets the camera's time pass.
    pub fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 100.0).round() as u32 {
            assert_eq!(self.m.run_for(0.01), Stop::Limit, "{}", self.m.serial());
            self.sound.extend(self.m.take_sound());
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
    /// Holds a key, by its code in the stock firmware, for 0.1 s, and gives the sound from then on for `seconds`.
    pub fn press(&mut self, key: u32, seconds: f64) -> Vec<i16> {
        self.sound.clear();
        self.m.hold(Some(key));
        self.run(0.1);
        self.m.hold(None);
        self.run(seconds - 0.1);
        std::mem::take(&mut self.sound)
    }
}

/// The ELF file of a game, a crate of ../games with an app of the same name.
pub fn game(name: &str, mute: bool) -> Vec<u8> {
    let (folder, options): (_, &[&str]) = match mute {
        true => ("mute", &["-p", name, "--features", "mute"]),
        false => ("", &["-p", name]),
    };
    cargo_build(folder, options);
    let release = Path::new("target").join(folder).join("armv4t-none-eabi/release");
    std::fs::read(sdk().join(release).join(name)).unwrap()
}

/// Starts any ELF file alone in the camera, whose ROM and flash are empty: no dumps are needed.
pub fn alone(app: &[u8]) -> Machine {
    let flash = vec![0xff; image::FLASH_SIZE];
    let mut m = Machine::app(vec![0; image::ROM_SIZE], flash, app).unwrap();
    m.power_key(false);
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

/// Watches the sound output's analogue part while a muted app runs: the last stage, its level and the reference voltage
/// (bits of the control register), and the output's supply.
pub struct Silence {
    before: (u32, u32),
    /// The output's volume at the last look: a muted app may only lower it
    pub volume: u32,
    pub samples: usize,
}
impl Silence {
    const CONTROL: u32 = 0xC00E_0000;
    const VOLUME: u32 = 0xC00E_002C;
    const SUPPLY: u32 = 0xD000_0064;
    fn now(m: &Machine) -> (u32, u32) {
        (
            m.bus.per.latched(Self::CONTROL) & 0x107F,
            m.bus.per.latched(Self::SUPPLY) & 0x100,
        )
    }
    /// From the state that the output is in now
    pub fn from_now_on(m: &mut Machine) -> Silence {
        m.take_sound();
        m.bus.log.entries.clear();
        Silence {
            before: Silence::now(m),
            volume: m.bus.per.latched(Self::VOLUME) & 0x3F,
            samples: 0,
        }
    }
    /// Looks at every value written to the registers since the last look, and at every sample. The log keeps four
    /// different values of a register at most: look often while the volume goes down.
    pub fn check(&mut self, m: &mut Machine) {
        let sound = m.take_sound();
        assert!(sound.iter().all(|s| *s == 0));
        self.samples += sound.len();
        assert_eq!(Silence::now(m), self.before);
        for ((a, write, ..), e) in &m.bus.log.entries {
            let right = |v: u32| match *a {
                Self::CONTROL => v & 0x107F == self.before.0,
                Self::SUPPLY => v & 0x100 == self.before.1,
                _ => v & 0x3F <= self.volume,
            };
            if !write || ![Self::CONTROL, Self::SUPPLY, Self::VOLUME].contains(a) {
                continue;
            }
            assert!(!e.more_values, "values were left out: {a:#x} {e:?}");
            for v in &e.values {
                assert!(right(*v), "{a:#x} {v:#x}");
            }
        }
        self.volume = m.bus.per.latched(Self::VOLUME) & 0x3F;
        m.bus.log.entries.clear();
    }
}
