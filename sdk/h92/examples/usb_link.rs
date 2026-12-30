//! What is printed goes to the computer over USB, and what the computer sends comes back in capitals. On the computer:
//! `tools/usb_link.py`, and `tools/usb_link.py send TEXT`. It ends by itself, with the loader for the next app, when
//! nothing has come for `QUIET`.
#![no_std]
#![no_main]
use h92::prelude::*;

h92::entry!(main);
h92::about!("USB link");

const QUIET: Micros = Micros::from_secs(30);

fn main(mut h: H92) {
    h.usb.connect();
    println!("hello from the camera");
    let mut last = Instant::now();
    let mut buffer = [0; 512];
    while last.elapsed() < QUIET {
        let n = h.usb.read(&mut buffer);
        if n > 0 {
            last = Instant::now();
            buffer[..n].make_ascii_uppercase();
            println!("{n}: {}", String::from_utf8_lossy(&buffer[..n]));
        }
        if h.keys.poll().is_some() {
            break;
        }
    }
    h92::usb::restart_to_loader()
}
