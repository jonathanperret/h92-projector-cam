//! The rescue program: repairs the flash over USB (`tools/rescue.py`), whatever has become of our firmware. The first stage
//! starts it from a place of its own, by a button. It needs nothing of the firmware, no card, no setting; it has no heap and
//! uses no interrupts: one loop does all, and feeds the watchdog. What it answers is in `lib.rs`.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(target_os = "none")]
mod camera;
#[cfg(target_os = "none")]
mod picture;

/// On the computer there is nothing to run.
#[cfg(not(target_os = "none"))]
fn main() {}
