//! An app that panics as soon as a computer is there.
#![no_std]
#![no_main]
use h92::prelude::*;

h92::entry!(main);

fn main(mut h: H92) {
    h.usb.serial();
    h92::usb::print_too(true);
    while !h92::usb::is_connected() {}
    panic!("on purpose");
}
