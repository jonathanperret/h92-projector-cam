//! Drivers for the Generalplus GPCV2247F, the ARM7TDMI system on a chip of the H92 projector camera.
//!
//! What the chip does, and how far each fact can be trusted, is in the hardware reference, `docs/hardware/soc`: one page
//! for most modules here. What is true of the camera's board only (which pin does what) is in the crate `h92`.
//!
//! Each peripheral is a token of [`Peripherals`], given out once; a driver's constructor takes its token.
#![cfg_attr(target_os = "none", no_std)]

pub mod adc;
#[cfg(target_os = "none")]
pub mod bootrom;
pub mod cache;
pub mod clock;
pub mod dac;
pub mod display;
pub mod dma;
pub mod ext_rtc;
pub mod gpio;
pub mod i2c;
pub mod image_conv;
pub mod interrupt;
pub mod jpeg;
pub mod mem;
pub mod mic;
pub mod peripherals;
pub mod reg;
pub mod regs;
pub mod rtc;
pub mod scaler;
pub mod sdc;
pub mod spifc;
#[cfg(target_os = "none")]
pub mod start;
#[cfg(target_os = "none")]
pub mod stock;
pub mod system;
pub mod time;
pub mod timer;
pub mod uart;
pub mod usb;

pub use peripherals::Peripherals;

/// A wait that took longer than the hardware should need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimedOut;
