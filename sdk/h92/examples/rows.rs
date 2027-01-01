//! A picture held in rows, turned for the screen by the image converter, and the time against the processor's.
#![no_std]
#![no_main]
use h92::prelude::*;
use h92::screen::{Rows, HEIGHT, WIDTH};

h92::entry!(main);

fn main(mut h: H92) {
    let mut rows = Rows::new();
    // Red grows to the right, green downwards; a white corner at the top left, a blue one at the bottom right
    for (i, p) in rows.0.iter_mut().enumerate() {
        let (x, y) = (i % WIDTH, i / WIDTH);
        *p = match (x, y) {
            (0..16, 0..16) => 0xFFFF,
            _ if x >= WIDTH - 16 && y >= HEIGHT - 16 => 0x001F,
            _ => ((x * 32 / WIDTH) << 11 | (y * 64 / HEIGHT) << 5) as u16,
        };
    }
    let start = Instant::now();
    h.screen.frame().copy_rows(&rows.0);
    let processor = start.elapsed();
    let by_hand: Vec<u16> = h.screen.frame().0.to_vec();
    h.screen.frame().fill(0);
    let start = Instant::now();
    h.screen.draw_rows(&rows).unwrap();
    let converter = start.elapsed();
    let same = h.screen.frame().0[..] == by_hand[..];
    println!(
        "same picture: {same}; processor {} us, converter {} us",
        processor.0, converter.0
    );
    h.screen.show_rows(&rows).unwrap();
    while h.buttons.wait() != Button::Power {}
}
