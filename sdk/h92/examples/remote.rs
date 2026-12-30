//! An app for the trials of `tools/remote.py`, with which a computer reads the screen, presses keys and shows pictures. It
//! shows and prints what the keys do; Ok starts and ends a screen that never stops changing. It goes to the loader for the
//! next app by itself after `QUIET` without a request, so that nobody needs to be at the camera.
#![no_std]
#![no_main]
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::text::Text;
use h92::embedded_graphics;
use h92::prelude::*;
use h92::remote;

h92::entry!(main);
h92::about!("Remote");

const QUIET: Micros = Micros::from_secs(30);

fn main(mut h: H92) {
    h.usb.connect();
    let started = Instant::now();
    let (mut moving, mut n, mut draw) = (false, 0u16, true);
    let mut lines = [String::from("no key yet"), String::new()];
    while remote::last_request().unwrap_or(started).elapsed() < QUIET {
        if let Some(event) = h.keys.poll() {
            let what = match event {
                Event::Pressed(k) => format!("{k:?} down"),
                Event::Released(k, time) => format!("{k:?} up after {} ms", time.as_millis()),
            };
            println!("{what}");
            moving ^= event == Event::Pressed(Key::Ok);
            lines = [what, core::mem::take(&mut lines[0])];
            draw = true;
        }
        if moving {
            // All pixels of a picture have the same colour, no two pictures in a row the same
            n = n.wrapping_add(0x0841);
            h.screen.frame().fill(n);
            h.screen.swap().unwrap();
            draw = true;
        } else if core::mem::take(&mut draw) {
            let style = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
            h.screen.clear(Rgb565::CSS_DARK_BLUE).ok();
            for (i, line) in ["H92 remote", &lines[0], &lines[1]].iter().enumerate() {
                Text::new(line, Point::new(20, 60 + 40 * i as i32), style)
                    .draw(&mut h.screen)
                    .ok();
            }
            h.screen.show().unwrap();
        }
    }
    h92::usb::restart_to_loader()
}
