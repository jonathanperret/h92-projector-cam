//! A quiet drive through a small town: everything but the hardware.
//!
//! [`Game::step`] advances the world by 1/64 s, [`Game::draw`] draws it into 320 x 240 palette indices, [`palette::build`]
//! gives the colours for the time of day. Integers only: the processor has no floating point.
#![cfg_attr(target_os = "none", no_std)]

extern crate alloc;

pub mod car;
#[rustfmt::skip]
pub mod city;
mod game;
mod hud;
pub mod map;
pub mod palette;
pub mod render;
pub mod traffic;

pub use game::{Cue, Errand, Game, Item, Screen, Settings, SoundState};
