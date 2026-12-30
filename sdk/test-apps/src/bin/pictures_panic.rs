//! Shows pictures from the computer, and panics after the first: if Left was pressed before, in the
//! middle of the USB device's own work, which serves nobody then.
#![no_std]
#![no_main]
use h92::prelude::*;

h92::entry!(main);

struct Bad;
impl core::fmt::Display for Bad {
    fn fmt(&self, _: &mut core::fmt::Formatter) -> core::fmt::Result {
        panic!("on purpose, while the message is written")
    }
}

fn main(mut h: H92) {
    let mut pictures = h.usb.pictures();
    let mut in_the_middle = false;
    while !pictures.next(&mut h.screen) {
        in_the_middle |= h.keys.poll() == Some(Event::Pressed(Key::Left));
    }
    if in_the_middle {
        println!("{}", Bad);
    }
    panic!("on purpose");
}
