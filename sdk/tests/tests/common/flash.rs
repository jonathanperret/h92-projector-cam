//! What `../../../image.py` makes, for the tests that start from the chip's reset.
#![allow(dead_code)] // each test takes what it needs
use h92_app_tests::built;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

/// The two versions of our firmware in the flash
pub const SLOTS: [usize; 2] = [0x10_0000, 0x40_0000];

/// The rescue program's record and program; the first stage is behind them
pub const RESCUE: usize = 0x7D_C000;

pub fn target(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
    std::fs::create_dir_all(&folder).unwrap();
    folder.join(name)
}

/// A run of `image.py`, with no word if it succeeds
pub fn tool(files: &[&str]) -> Result<(), String> {
    let tool = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../image.py");
    let mut python = Command::new("python3");
    for (key, _) in std::env::vars() {
        if key.starts_with("CARGO") || key.starts_with("RUSTUP_TOOLCHAIN") || key.starts_with("RUSTC") {
            python.env_remove(key);
        }
    }
    let done = python.arg(tool).args(files).output().unwrap();
    let why = String::from_utf8_lossy(&done.stderr).into_owned();
    if done.status.success() { Ok(()) } else { Err(why) }
}
/// The file that a command of `image.py` makes; `name` keeps tests that run side by side apart.
pub fn made(what: &str, elf: Option<PathBuf>) -> Vec<u8> {
    made_as(what, what, &[], elf)
}
pub fn made_as(name: &str, what: &str, options: &[&str], elf: Option<PathBuf>) -> Vec<u8> {
    let out = target(&format!("../{name}.bin"));
    let rescue = built("test-apps", "--bin", "stand_in");
    let brought = ["--rescue", rescue.to_str().unwrap()];
    let options = if matches!(what, "image" | "rehearse" | "trial") {
        [options, &brought].concat()
    } else {
        options.to_vec()
    };
    let files: Vec<_> = elf.iter().chain([&out]).map(|f| f.to_str().unwrap()).collect();
    tool(&[&[what], &options[..], &files[..]].concat()).unwrap();
    std::fs::read(out).unwrap()
}
pub fn firmware() -> PathBuf {
    built("firmware", "--bin", "firmware")
}
pub fn image() -> Vec<u8> {
    static IMAGE: OnceLock<Vec<u8>> = OnceLock::new();
    IMAGE.get_or_init(|| made("image", Some(firmware()))).clone()
}

pub fn crc32(d: &[u8]) -> u32 {
    !d.iter().fold(!0, |c, b| {
        (0..8).fold(
            c ^ *b as u32,
            |c, _| if c & 1 != 0 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 },
        )
    })
}
