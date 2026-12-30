//! The stock firmware without sound: words to change in a copy of its program in RAM. Only for the first stage's rehearsal:
//! `../../boot/src/main.rs` includes this file. The crate h92 does not use it.

/// A word changed in the copy: its place, what the flash holds there, what the copy gets
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Change(pub usize, pub u32, pub u32);

/// `soc/audio.md`, "To silence the stock firmware"
pub const SILENT: &[Change] = &[
    // The player of the keys' sounds, the start-up sound and the music returns 0 without playing, as it can do by itself
    Change(0x6_5B0C, 0xE59F_0328, 0xE3A0_0000),
    Change(0x6_5B10, 0xEB00_0745, 0xEA00_0021),
    // For sounds that do not use it. The volume: 0 at the set-up, and 0 whatever is asked for
    Change(0x1_9320, 0xE3A0_1010, 0xE3A0_1000),
    Change(0x1_97DC, 0xE182_0000, 0xE1A0_0002),
    // The output's last stage is switched on neither at the set-up nor for a sound
    Change(0x1_9494, 0xE52D_E004, 0xE1A0_F00E),
    Change(0x1_9474, 0x1381_100F, 0xE1A0_0000),
];
