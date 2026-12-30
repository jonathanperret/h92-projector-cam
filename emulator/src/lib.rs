//! Emulator for the H92 projector camera (Generalplus GPCV2247F). See README.md.
//!
//! `cpu` knows nothing of the camera; `bus` holds the memories, the address map and the access log;
//! `periph` holds the peripherals. `machine` ties them together.

pub mod bus;
pub mod cache;
pub mod cardimage;
pub mod computer;
pub mod cpu;
pub mod debug;
pub mod elf;
pub mod image;
pub mod jpeg;
pub mod log;
pub mod machine;
pub mod periph;
pub mod pixels;
pub mod scene;
