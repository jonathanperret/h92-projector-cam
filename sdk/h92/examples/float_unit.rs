//! Is there a floating-point co-processor, as the datasheet says? Reads the identity register of a VFP and the status of
//! an FPA. Where no co-processor answers, the instruction is undefined, and the app catches that. It plays no sound.
#![no_std]
#![no_main]
use core::arch::{asm, global_asm};
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::text::Text;
use h92::prelude::*;

h92::entry!(main);
h92::about!("Float unit");

// Leaves 1 in r1 and goes on after the instruction
global_asm!(".arm", "answer_undefined:", "mov r1, #1", "movs pc, lr");
extern "C" {
    fn answer_undefined();
}

/// The vector for undefined instructions
const VECTOR: *mut u32 = core::ptr::with_exposed_provenance_mut(4);

/// `mrc` to r0: the value, or `None` if the instruction is undefined.
macro_rules! read {
    ($instruction:literal) => {
        critical_section::with(|_| {
            let (value, undefined): (u32, u32);
            // SAFETY: the image starts at 0 with the vectors, in RAM. No interrupt comes between, and the old vector is
            // back before anything else runs. The instruction itself changes r0 only
            unsafe {
                let old = VECTOR.read_volatile();
                // `b answer_undefined`: from 8 bytes further on, in words
                let far = (answer_undefined as *const () as u32).wrapping_sub(VECTOR as u32 + 8);
                VECTOR.write_volatile(0xEA00_0000 | far >> 2 & 0xFF_FFFF);
                asm!(
                    concat!(".inst ", $instruction),
                    inout("r0") 0 => value,
                    inout("r1") 0 => undefined,
                    out("lr") _,
                );
                VECTOR.write_volatile(old);
            }
            (undefined == 0).then_some(value)
        })
    };
}

fn main(mut h: H92) {
    let _serial = h.usb.serial();
    h92::usb::print_too(true);
    let mut lines = String::from("Floating-point unit\n\n");
    // mrc p10, 7, r0, c0, c0, 0 and mrc p1, 1, r0, c0, c0, 0
    let answers = [
        ("VFP identity", read!("0xEEF00A10")),
        ("FPA status", read!("0xEE300110")),
    ];
    for (name, answer) in answers {
        lines += &match answer {
            Some(value) => format!("{name}:\n  {value:#010x}\n"),
            None => format!("{name}:\n  undefined\n"),
        };
    }
    lines += "\nPower: leave";
    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    let mut said = None::<Instant>;
    loop {
        // Again and again, for a computer that listens later
        if said.is_none_or(|t| t.elapsed() > Micros::from_secs(2)) {
            said = Some(Instant::now());
            println!("{lines}\ndone");
            h.screen.clear(Rgb565::BLACK).ok();
            Text::new(&lines, Point::new(20, 40), white).draw(&mut h.screen).ok();
            h.screen.show().unwrap();
        }
        if let Some(Event::Released(Button::Power, _)) = h.buttons.poll() {
            return;
        }
    }
}
