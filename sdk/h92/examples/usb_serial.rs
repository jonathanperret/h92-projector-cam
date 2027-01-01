//! The camera as a serial port of the computer: what the computer sends comes back in capitals, and on the screen.
//!
//! On macOS, for example: `screen /dev/cu.usbmodemH921`. Then `stty -f /dev/cu.usbmodemH921 1200` makes the camera ready
//! for the next app.
#![no_std]
#![no_main]
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::text::Text;
use h92::prelude::*;

h92::entry!(main);

fn main(mut h: H92) {
    let mut serial = h.usb.serial();
    h92::usb::print_too(true);
    println!("hello from the camera");
    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    let mut received = 0;
    let mut shown = None;
    let mut buffer = [0; 256];
    loop {
        match h.buttons.poll() {
            // The check mark: ready for the next app, without anything of the flash
            Some(Event::Pressed(Button::Ok)) => h92::usb::start_own_loader(),
            Some(_) => return,
            None => {}
        }
        // No more than there is room to answer
        let n = serial.room().min(buffer.len());
        let n = serial.read(&mut buffer[..n]);
        buffer[..n].make_ascii_uppercase();
        serial.write(&buffer[..n]);
        received += n;
        let now = (serial.is_open(), received);
        if shown != Some(now) {
            shown = Some(now);
            let open = if now.0 { "open" } else { "closed" };
            let text = format!(
                "USB serial port: {open}\n{received} bytes received\n\nCheck mark: loader\nAny other button: end"
            );
            h.screen.clear(Rgb565::BLACK).ok();
            Text::new(&text, Point::new(20, 40), white).draw(&mut h.screen).ok();
            h.screen.show().unwrap();
        }
    }
}
