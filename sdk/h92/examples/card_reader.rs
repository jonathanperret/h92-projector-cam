//! The card as a disk of the computer, which can read and write it, until the computer ejects it or a button is pressed.
#![no_std]
#![no_main]
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::text::Text;
use h92::prelude::*;

h92::entry!(main);

fn main(mut h: H92) {
    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    let text = "Card reader\n\nEject the disk on the\ncomputer, then press a button";
    h.screen.clear(Rgb565::BLACK).ok();
    Text::new(text, Point::new(20, 40), white).draw(&mut h.screen).ok();
    h.screen.show().unwrap();
    let why = h.usb.disk(&mut h.card, || h.buttons.poll().is_some());
    println!("{why:?}");
}
