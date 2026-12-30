//! Everything at once on USB: the card as a disk, the camera as a webcam, and the link. **The computer can write to the
//! card.** It ends by itself, with the loader for the next app, when the disk is ejected; or when no computer has the camera
//! for `ALONE`; a key ends it too.
#![no_std]
#![no_main]
use h92::prelude::*;

h92::entry!(main);
h92::about!("USB share");

const ALONE: Micros = Micros::from_secs(60);

fn main(mut h: H92) {
    let mut last = Instant::now();
    let mut lent = h.usb.lend(&mut h.card).unwrap();
    println!("card lent");
    while lent.step() && last.elapsed() < ALONE && h.keys.poll().is_none() {
        if let Err(e) = lent.usb().webcam(&mut h.sensor, &mut h.i2c) {
            println!("webcam: {e:?}");
        }
        if h92::usb::is_connected() {
            last = Instant::now();
        }
    }
    drop(lent);
    println!("card back");
    // The computer can still read that
    h92::sleep(Micros::from_secs(1));
    h92::usb::restart_to_loader()
}
