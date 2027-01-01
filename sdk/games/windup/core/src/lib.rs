//! Windup Post: a clockwork postman carries parcels through a toy town laid out on a rug, on foot or in any tin car they
//! borrow, while robot vacuums tidy away whoever makes a mess. Pictures the player takes hang on the roofs. Everything
//! but the hardware.
//!
//! [`Game::step`] advances the world by 1/64 s, [`Game::draw`] draws it into 320 x 240 palette indices
//! ([`palette::colour`]). World: x to the east, y to the south, in 1/65536 pixel; angles: 65536 to the turn, 0 = north,
//! clockwise.
#![cfg_attr(target_os = "none", no_std)]

pub mod album;
mod draw;
mod game;
pub mod palette;
mod tiles;
pub mod town;

/// The buttons named on the screen, as the markers of their icons: each help line takes its buttons from here.
pub mod buttons {
    pub const GO: char = '⏏';
    pub const STOP: char = '◁';
    pub const LEFT: char = '▣';
    pub const RIGHT: char = '▷';
    /// In and out of a car.
    pub const CAR: char = '✓';
    /// Marble or horn; starts; takes the picture.
    pub const ACTION: char = '✓';
    pub const PORTRAIT: char = '▣';
    pub const POWER: char = '⏻';
}
pub use album::Album;
pub use game::{Car, Cue, Driver, Game, Job, Kind, Screen, SoundState};
