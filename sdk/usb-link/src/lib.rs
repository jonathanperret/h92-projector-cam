//! The link between the camera and our programs on the computer: its requests ([`wire`]), and what serves those that load an
//! app, start it, and look at the memory ([`load`]). For the apps' composite device (`../../h92/src/usb/link.rs`) and for the
//! rescue program (`../../rescue`), so without a heap and without interrupts.
#![cfg_attr(target_os = "none", no_std)]

pub mod load;
mod memory;
pub mod wire;
