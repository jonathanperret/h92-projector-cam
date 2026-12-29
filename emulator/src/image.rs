//! Loading the dumps. They are read by path and never copied here.
use std::path::{Path, PathBuf};

pub const ROM_SIZE: usize = 0x8000;
pub const FLASH_SIZE: usize = 0x80_0000;
/// Offset of the code in the flash, and its length (header words 1 and 4).
pub const FW_OFFSET: usize = 0x200;
pub const FW_SIZE: usize = 0xb_5400;

pub fn dumps_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../dumps")
}

pub fn load(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The one-byte patch of tools/mkupdate.py: `mov r0,#1` to `mov r0,#2` at 0x10794.
pub fn patch_usb_unlock(flash: &mut [u8]) -> Result<(), String> {
    let at = 0x1_0994;
    if flash[at..at + 4] != [0x01, 0, 0xa0, 0xe3] {
        return Err(
            "usb-unlock: this image does not hold the expected instruction at 0x10994".into(),
        );
    }
    flash[at] = 2;
    Ok(())
}
