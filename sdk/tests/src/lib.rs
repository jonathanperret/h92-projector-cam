//! Builds the SDK's example apps and starts them in the emulator.
use h92emu::image;
use h92emu::machine::{Machine, Stop};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Makes the ELF file of an example of the crate `h92`.
pub fn example(name: &str) -> Vec<u8> {
    let sdk: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut cargo = Command::new("cargo");
    // What this cargo set for the test is not for the other one, which has its own toolchain and target
    for (key, _) in std::env::vars() {
        if key.starts_with("CARGO") || key.starts_with("RUSTUP_TOOLCHAIN") || key == "RUSTC" {
            cargo.env_remove(key);
        }
    }
    let done = cargo
        .args(["build", "--release", "--quiet", "-p", "h92", "--example", name])
        .current_dir(&sdk)
        .status()
        .expect("cargo does not start");
    assert!(done.success(), "{name} does not build");
    let file = sdk.join("target/armv4t-none-eabi/release/examples").join(name);
    std::fs::read(file).unwrap()
}

/// Starts an example alone in the camera: no stock firmware has run before it.
pub fn start(name: &str) -> Machine {
    let flash = vec![0xff; image::FLASH_SIZE];
    let mut m = Machine::app(vec![0; image::ROM_SIZE], flash, &example(name)).unwrap();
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
