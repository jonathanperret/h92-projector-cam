//! An app that ends in the way that a button asks for.
#![no_std]
#![no_main]
use h92::prelude::*;

h92::entry!(main);
h92::about!("Ways to end", icon: &ICON);

const ICON: [u8; 2048] = {
    let mut icon = [0; 2048];
    let mut i = 0;
    while i < 1024 {
        // A disk, on nothing
        let (x, y) = ((i % 32) as i32 - 16, (i / 32) as i32 - 16);
        let colour: u16 = if x * x + y * y < 240 { 0xFD20 } else { 0xF81F };
        [icon[2 * i], icon[2 * i + 1]] = colour.to_le_bytes();
        i += 1;
    }
    icon
};

/// What the start must clear, and what it must bring anew
static mut ZERO: [u32; 1000] = [0; 1000];
static mut SEVEN: u32 = 7;

fn main(mut h: H92) {
    let (zero, seven) = (&raw mut ZERO, &raw mut SEVEN);
    // SAFETY: nothing else uses them
    let good = unsafe {
        let good = zero.read_volatile().iter().all(|w| *w == 0) && seven.read_volatile() == 7;
        zero.write_volatile([1; 1000]);
        seven.write_volatile(8);
        good
    };
    println!("app: {good}, home {}", h92::exec::has_home());
    // All of the heap: the home must survive it
    let mut all = Vec::<Vec<u32>>::new();
    while h92::heap_free() > 0x8000 {
        all.push(vec![0xDEAD_BEEF; 0x1000]);
    }
    println!("app: filled {}", all.len());
    h.screen.clear(Rgb565::BLUE).ok();
    h.screen.show().unwrap();
    loop {
        match h.buttons.wait() {
            Button::Ok => return,
            Button::Left => panic!("as you wish"),
            Button::Right => {
                // Damages the home's copy
                // SAFETY: none; that is the point
                unsafe { (0x7F_FF00 as *mut [u32; 16]).write_volatile([0; 16]) };
                (0..200).for_each(|i| unsafe { ((0x7F_C000 + 4 * i) as *mut u32).write_volatile(1) });
                return;
            }
            _ => {}
        }
    }
}
