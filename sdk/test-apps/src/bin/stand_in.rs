//! Stands for the rescue program in the tests of the start: says that it runs, and how it was started.
#![no_std]
#![no_main]
use h92::prelude::*;

h92::entry!(main);

static mut SEVEN: u32 = 7;

fn main(mut h: H92) {
    let seven = &raw mut SEVEN;
    // SAFETY: nothing else uses it
    let fresh = unsafe { seven.read_volatile() } == 7;
    // SAFETY: as before
    unsafe { seven.write_volatile(8) };
    println!("stand-in: fresh {fresh}, home {}", h92::exec::has_home());
    h.screen.clear(Rgb565::BLUE).ok();
    h.screen.show().unwrap();
    loop {
        h.buttons.poll();
    }
}
