//! Keeps the link that every app starts with, and goes back to the disk by itself: Projector.
#![no_std]
#![no_main]
use h92::prelude::*;

h92::entry!(main);

fn main(mut h: H92) {
    while h.buttons.wait() != Button::Projector {}
    h92::usb::restart_to_loader()
}
