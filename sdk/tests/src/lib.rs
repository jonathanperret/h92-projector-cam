//! Runs an app of the SDK in the emulator, for the tests.
mod apps;
pub use apps::*;

use h92emu::image::dumps_dir;
use h92emu::machine::{Machine, Stop};
use h92emu::periph::sdc::Card;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;

/// Instructions in a second of the camera's time (the emulator's guess: 2 clock cycles each)
pub const SECOND: u64 = 72_000_000;

/// Has cargo build an app, and gives its ELF file. `kind` is `--bin` or `--example`.
pub fn build(package: &str, kind: &str, name: &str) -> PathBuf {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let sdk = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut cargo = Command::new("cargo");
    for (key, _) in std::env::vars() {
        if key.starts_with("CARGO") || key.starts_with("RUSTUP_TOOLCHAIN") || key.starts_with("RUSTC") {
            cargo.env_remove(key);
        }
    }
    let status = cargo
        .current_dir(&sdk)
        .args(["build", "--release", "--quiet", "-p", package, kind, name])
        .status()
        .expect("cargo does not start");
    assert!(status.success(), "{name} does not build");
    let folder = if kind == "--example" { "examples/" } else { "" };
    sdk.join(format!("target/armv4t-none-eabi/release/{folder}{name}"))
}

/// The loadable segments of an ELF file for ARM: address, contents.
pub fn segments(elf: &[u8]) -> Vec<(u32, &[u8])> {
    let half = |at: usize| u16::from_le_bytes(elf[at..at + 2].try_into().unwrap()) as usize;
    let word = |at: usize| u32::from_le_bytes(elf[at..at + 4].try_into().unwrap());
    assert_eq!(&elf[..4], b"\x7fELF");
    (0..half(44))
        .map(|i| word(28) as usize + i * half(42))
        .filter(|&h| word(h) == 1 && word(h + 16) > 0)
        .map(|h| (word(h + 8), &elf[word(h + 4) as usize..][..word(h + 16) as usize]))
        .collect()
}

fn dump(name: &str) -> Vec<u8> {
    std::fs::read(dumps_dir().join(name)).expect("the dumps are needed")
}

pub struct Camera {
    pub m: Machine,
}

impl Camera {
    /// The stock firmware as far as `steps` instructions bring it, with this card, the power key released.
    pub fn stock(card: Option<Vec<u8>>, steps: u64) -> Camera {
        let mut m = Machine::from_reset(dump("bootrom.bin"), dump("flash.bin"));
        m.bus.per.sdc.card = card.map(Card::new);
        m.bus.per.uart.echo = false;
        let mut c = Camera { m };
        if steps > 0 {
            c.m.run(steps.min(100_000_000), &[], |_| {});
            c.m.bus.per.sys.power = 0;
            c.m.run(steps.saturating_sub(100_000_000), &[], |_| {});
        }
        c.m.bus.per.sys.power = 0;
        c
    }
    /// Puts the app in the place of what runs, and starts it.
    pub fn start(&mut self, elf: &[u8]) {
        self.m.bus.sdram_at_0 = true;
        for (address, data) in segments(elf) {
            self.m.bus.poke(address, data);
        }
        self.m.cpu.set_cpsr(0xD3);
        self.m.cpu.set_pc_bx(0);
        self.m.bus.per.uart.out.clear();
    }
    /// Runs until `done`, asked every 100000 instructions; panics after `limit` of them.
    pub fn until(&mut self, limit: u64, mut done: impl FnMut(&mut Camera) -> bool) {
        let end = self.m.cpu.steps + limit;
        while !done(self) {
            let stop = self.m.run(100_000, &[], |_| {});
            assert!(stop == Stop::Limit, "{stop:?} after:\n{}", self.said());
            assert!(self.m.cpu.steps < end, "nothing more after:\n{}", self.said());
        }
    }
    pub fn run(&mut self, steps: u64) {
        let end = self.m.cpu.steps + steps;
        self.until(2 * steps, |c| c.m.cpu.steps >= end);
    }
    /// What the app printed on the serial port.
    pub fn said(&self) -> String {
        String::from_utf8_lossy(&self.m.bus.per.uart.out).into_owned()
    }
    /// Runs until the app has printed `text`, and gives all that it printed.
    pub fn until_said(&mut self, limit: u64, text: &str) -> String {
        self.until(limit, |c| c.said().contains(text));
        self.said()
    }
    pub fn card(&self) -> &[u8] {
        &self.m.bus.per.sdc.card.as_ref().expect("no card").data
    }
}
