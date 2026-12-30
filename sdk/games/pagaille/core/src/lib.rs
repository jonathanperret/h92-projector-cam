//! La Grande Pagaille: races in odd vehicles over hills, water, snow and other planets, with two commentators who do not help.
//! Everything but the hardware.
//!
//! [`Game::step`] advances the world by 1/64 s, [`Game::draw`] draws it into 320 x 240 palette indices, [`palette::build`] gives
//! the colours of a circuit. Integers only: the processor has no floating point.
//! World: x to the east, z to the north, y up; angles: 65536 to the turn, 0 = north, clockwise.
#![cfg_attr(target_os = "none", no_std)]

extern crate alloc;

mod game;
pub mod hud;
mod models;
pub mod palette;
mod race;
mod render;
pub mod talk;
pub mod tracks;
pub mod vehicles;
pub mod world;

pub use game::{Cue, Game, Item, Mode, Screen, SoundState};
pub use race::{Controls, Race, Racer};
