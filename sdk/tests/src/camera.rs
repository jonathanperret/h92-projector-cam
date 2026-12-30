//! Runs an app with a memory card in the emulator, and looks at the card.
use crate::dump;
use h92emu::machine::{Machine, Stop};
use h92emu::periph::sdc::Card;
use std::io::{Cursor, Read, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;

/// Instructions in a second of the camera's time (the emulator's guess: 2 clock cycles each)
pub const SECOND: u64 = 72_000_000;

/// Has cargo build an app, and gives its ELF file. `kind` is `--bin` or `--example`.
pub fn built(package: &str, kind: &str, name: &str) -> PathBuf {
    build_in("", package, kind, name)
}
/// The same with the feature `mute`.
pub fn built_mute(package: &str, kind: &str, name: &str) -> PathBuf {
    build_in("mute", package, kind, name)
}
fn build_in(folder: &str, package: &str, kind: &str, name: &str) -> PathBuf {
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
        .args(if folder.is_empty() {
            &[][..]
        } else {
            &["--features", "h92/mute"]
        })
        .args(["--target-dir", &format!("target/{folder}")])
        .status()
        .expect("cargo does not start");
    assert!(status.success(), "{name} does not build");
    let kind = if kind == "--example" { "examples/" } else { "" };
    sdk.join("target")
        .join(folder)
        .join(format!("armv4t-none-eabi/release/{kind}{name}"))
}

pub struct Camera {
    pub m: Machine,
}

impl Camera {
    /// A camera just switched on, with this card, where the app runs instead of the stock firmware.
    pub fn with_app(card: Option<Vec<u8>>, elf: &[u8]) -> Camera {
        let mut m = Machine::from_reset(dump("bootrom.bin"), dump("flash.bin"));
        m.bus.per.sdc.card = card.map(Card::new);
        m.bus.per.sys.power = 0;
        m.start_app(elf).unwrap();
        Camera { m }
    }
    /// The app takes over from the stock firmware, which has started, up to its home menu.
    pub fn taken_over(card: Option<Vec<u8>>, elf: &[u8]) -> Camera {
        let mut m = Machine::from_reset(dump("bootrom.bin"), dump("flash.bin"));
        m.bus.per.sdc.card = card.map(Card::new);
        m.run(100_000_000, &[], |_| {});
        m.bus.per.sys.power = 0;
        m.run(230_000_000, &[], |_| {});
        m.bus.per.uart.out.clear();
        m.take_over(elf).unwrap();
        Camera { m }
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
        String::from_utf8_lossy(&self.m.bus.per.uart.out).replace('\r', "")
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

/// Numbers without a pattern, always the same.
pub fn noise(bytes: usize, seed: u32) -> Vec<u8> {
    let mut x = seed;
    let mut next = || {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (x >> 24) as u8
    };
    (0..bytes).map(|_| next()).collect()
}

/// Where the partition of a card starts, in bytes
fn partition(card: &[u8]) -> usize {
    u32::from_le_bytes(card[454..458].try_into().unwrap()) as usize * 512
}

pub type Files<'a> = fatfs::FileSystem<Cursor<&'a mut [u8]>>;

/// The files of a card's image, by the crate `fatfs`, a second opinion on what the SDK did.
pub fn files(card: &mut [u8]) -> Files<'_> {
    let at = partition(card);
    fatfs::FileSystem::new(Cursor::new(&mut card[at..]), fatfs::FsOptions::new()).expect("no file system")
}

pub fn read(files: &Files, path: &str) -> Vec<u8> {
    let mut d = vec![];
    let mut file = files
        .root_dir()
        .open_file(path)
        .unwrap_or_else(|e| panic!("{path}: {e}"));
    file.read_to_end(&mut d).unwrap();
    d
}

/// A card of `mib` MiB with one empty partition of this kind. FAT32 needs 34 MiB, in clusters of one block.
pub fn empty_card(mib: usize, kind: fatfs::FatType) -> Vec<u8> {
    const START: usize = 2048;
    let mut card = vec![0; mib << 20];
    let blocks = (card.len() / 512 - START) as u32;
    card[450] = if kind == fatfs::FatType::Fat32 { 0x0C } else { 6 };
    card[454..458].copy_from_slice(&(START as u32).to_le_bytes());
    card[458..462].copy_from_slice(&blocks.to_le_bytes());
    card[510..512].copy_from_slice(&[0x55, 0xAA]);
    let options = fatfs::FormatVolumeOptions::new().fat_type(kind);
    let options = match kind {
        fatfs::FatType::Fat32 => options.bytes_per_cluster(512),
        _ => options,
    };
    fatfs::format_volume(Cursor::new(&mut card[START * 512..]), options).unwrap();
    card
}

/// Puts files on a card, with the folders in their paths.
pub fn fill(card: &mut [u8], contents: &[(&str, &[u8])]) {
    let files = files(card);
    let root = files.root_dir();
    for (path, d) in contents {
        for (i, _) in path.match_indices('/') {
            // Several files may share a folder
            root.create_dir(&path[..i]).unwrap();
        }
        root.create_file(path).unwrap().write_all(d).unwrap();
    }
}
