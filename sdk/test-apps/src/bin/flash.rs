//! Reads the flash, by its window and by the controller's commands.
#![no_std]
#![no_main]
use h92::prelude::*;

h92::entry!(main);

fn sum(d: &[u8]) -> u32 {
    d.iter().fold(0u32, |s, b| s.rotate_left(5) ^ *b as u32)
}

fn main(mut h: H92) {
    let before = sum(&h.flash.contents()[..0x1_0000]);
    println!("id: {:x?}", h.flash.id());
    println!("unique: {:x?}", h.flash.unique_number());
    println!("start: {:x?}", &h.flash.contents()[..4]);
    println!("end: {:x?}", h.flash.contents().last());
    println!("same: {}", before == sum(&h.flash.contents()[..0x1_0000]));
    println!("done");
    loop {
        h.buttons.poll();
    }
}
