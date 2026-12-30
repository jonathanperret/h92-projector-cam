//! An app that has taken all the memory, and sends one picture after the other: each has one colour, never that of the one
//! before. Left ends it with a panic.
#![no_std]
#![no_main]
use h92::prelude::*;

h92::entry!(main);

fn main(mut h: H92) {
    h.usb.connect();
    while !h92::usb::is_connected() {}
    let mut all: Vec<Vec<u8>> = Vec::with_capacity(64);
    let mut size = 1 << 22;
    // The last 32 KiB are for the answers of the link
    while size >= 1 << 14 {
        let mut part = Vec::new();
        if h92::heap_free() < size + (1 << 15) || part.try_reserve_exact(size).is_err() {
            size /= 2;
            continue;
        }
        all.push(part);
    }
    println!("{} bytes left", h92::heap_free());
    let mut colour = 0u16;
    while h.keys.poll() != Some(Event::Pressed(Key::Left)) {
        colour = colour.wrapping_add(0x0841);
        h.screen.frame().fill(colour);
        h.screen.swap().unwrap();
    }
    panic!("on purpose, with {} parts", all.len());
}
