//! Shows pictures from the computer, and panics after the first.
#![no_std]
#![no_main]
use h92::prelude::*;

h92::entry!(main);

fn main(mut h: H92) {
    let mut pictures = h.usb.pictures();
    while !pictures.next(&mut h.screen) {}
    panic!("on purpose");
}
