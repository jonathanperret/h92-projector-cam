//! Stands for a firmware that is alone in the flash and that a computer can always reach. The apps come back to it.
#![no_std]
#![no_main]
use h92::prelude::*;

h92::entry!(main, home);
h92::about!("Reachable");

/// `image.py` wants it
#[no_mangle]
static FROM_FLASH: u32 = 0;

fn main(mut h: H92) {
    // SAFETY: a static that `image.py` has changed behind the compiler's back
    let from_flash = unsafe { core::ptr::addr_of!(FROM_FLASH).read_volatile() };
    h.usb.serial();
    println!("home: from flash {from_flash}, returned {:?}", h92::exec::returned());
    let mut connected = false;
    loop {
        if h92::usb::is_connected() != connected {
            connected = !connected;
            println!("home: connected {connected}");
        }
        match h.buttons.poll() {
            Some(Event::Pressed(Button::Ok)) => {
                let end = h
                    .usb
                    .disk(&mut h.card, || h.buttons.poll() == Some(Event::Pressed(Button::Right)));
                println!("home: disk {end:?}");
            }
            Some(Event::Pressed(Button::Projector)) => h92::usb::restart_to_loader(),
            Some(Event::Pressed(Button::Left)) => h92::usb::restart_to_download_mode(),
            _ => {}
        }
    }
}
