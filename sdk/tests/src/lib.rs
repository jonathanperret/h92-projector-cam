//! Runs an example app in the emulator, for the tests in `tests/`.
mod camera;
pub use camera::*;

use h92emu::machine::{Machine, Stop};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;

fn sdk() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Builds the examples, with `options`, in a folder of `sdk/target`.
fn build(folder: &str, options: &[&str]) {
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(sdk())
        .args(["build", "--release", "--examples", "--quiet"]);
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
        true => ("mute", &["--features", "h92/mute"]),
        false => ("", &[]),
    };
    BUILT[mute as usize].call_once(|| build(folder, options));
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
        let mut m = Machine::from_reset(dump("bootrom.bin"), dump("flash.bin"));
        m.power_key(true);
        assert_eq!(m.run_for(1.5), Stop::Limit);
        m.power_key(false);
        assert_eq!(m.run_for(4.0), Stop::Limit);
        m.take_over(&elf).unwrap();
        m.take_sound();
        m.bus.log.entries.clear();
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

/// Whether two colours differ by no more than `by` in red, green and blue.
pub fn close(a: [u8; 3], b: [u8; 3], by: u8) -> bool {
    a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= by)
}
