//! The camera as a webcam. On macOS: Photo Booth, or QuickTime Player, New Movie Recording. It ends by itself, with the
//! loader for the next app, when no computer has taken pictures for `QUIET`; a key ends it too.
#![no_std]
#![no_main]
use h92::prelude::*;

h92::entry!(main);
h92::about!("USB webcam");

const QUIET: Micros = Micros::from_secs(60);

fn main(mut h: H92) {
    h.usb.connect();
    let mut last = Instant::now();
    let mut on = false;
    while last.elapsed() < QUIET && h.keys.poll().is_none() {
        if let Err(e) = h.usb.webcam(&mut h.sensor, &mut h.i2c) {
            println!("webcam: {e:?}");
        }
        let now = h.usb.webcam_is_on();
        if now {
            last = Instant::now();
        }
        if now != on {
            on = now;
            println!("pictures: {on}");
        }
    }
    h92::usb::restart_to_loader()
}
