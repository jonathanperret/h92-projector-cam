//! What the games share and no hardware sees: fixed point, polygons, letters, the keys and their icons.
//!
//! A game draws into [`Pixels`], 320 x 240 palette indices in rows, and advances by [`STEPS`] steps a second. Integers
//! only: the processor has no floating point, and no divide instruction either.
#![cfg_attr(target_os = "none", no_std)]

extern crate alloc;

pub mod fixed;
pub mod icons;
#[rustfmt::skip]
mod icons_data;
pub mod letters;
pub mod raster;
pub mod synth;
pub mod text;
#[rustfmt::skip]
mod trig;

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 240;
/// One picture: palette indices, row after row.
pub type Pixels = [u8; WIDTH * HEIGHT];
/// [`Pixels`] where words can be written.
#[repr(C, align(16))]
pub struct Picture(pub Pixels);
/// Steps of the simulation per second.
pub const STEPS: i32 = 64;

/// The keys that are down, as bits. On the camera at most two of the first five, and `LEFT` without `RIGHT`. Up and down
/// are under the left thumb, left and right under the right one.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Held(pub u8);
impl Held {
    /// The key with the projection screen
    pub const UP: u8 = 1;
    /// The triangle below it
    pub const DOWN: u8 = 2;
    /// The key with the camera
    pub const LEFT: u8 = 4;
    /// The triangle below it
    pub const RIGHT: u8 = 8;
    /// The check mark
    pub const OK: u8 = 16;
    /// Also the way out: held for three seconds it restarts the camera
    pub const POWER: u8 = 32;
    pub fn has(self, key: u8) -> bool {
        self.0 & key != 0
    }
}
