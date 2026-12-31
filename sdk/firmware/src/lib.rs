//! Our firmware for the H92 projector camera, all but its first lines, which are in `main.rs`.
//!
//! [`app::App`] is the whole of it: it reads keys, draws, and asks a [`board::Board`] for everything else. The tests give
//! it a board that is only memory, so they run on the computer.
#![cfg_attr(target_os = "none", no_std)]
extern crate alloc;

pub mod alarm;
pub mod app;
pub mod art;
pub mod avi;
pub mod battery;
pub mod board;
pub mod draw;
pub mod favourites;
pub mod film;
pub mod idle;
pub mod input;
pub mod names;
pub mod photo;
pub mod screens;
pub mod settings;
pub mod song;
pub mod store;
pub mod text;
pub mod update;
