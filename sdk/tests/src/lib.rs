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

/// Makes the ELF file of an app in C; `source` is its path from the folder `h92-c`.
pub fn c_app(source: &str) -> Vec<u8> {
    let c = Path::new(env!("CARGO_MANIFEST_DIR")).join("../h92-c");
    let name = Path::new(source).file_stem().unwrap().to_str().unwrap();
    // A folder of its own, away from the one of the test that runs beside it
    let out = c.join("../target/c-tests").join(name).join("app.elf");
    let done = Command::new("python3")
        .arg(c.join("build.py"))
        .arg(c.join(source))
        .args(["-Werror", "-o"])
        .arg(&out)
        .status()
        .expect("python3 does not start");
    assert!(done.success(), "{source} does not build");
    std::fs::read(out).unwrap()
}

/// Starts an example alone in the camera: no stock firmware has run before it.
pub fn start(name: &str) -> Machine {
    start_app(&example(name))
}

/// The same for any app's ELF file.
pub fn start_app(elf: &[u8]) -> Machine {
    let flash = vec![0xff; image::FLASH_SIZE];
    let mut m = Machine::app(vec![0; image::ROM_SIZE], flash, elf).unwrap();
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
