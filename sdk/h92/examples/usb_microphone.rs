//! The camera as a sound input of the computer, with the sign on the screen while the computer listens. Nothing is
//! recorded before that. It ends by itself, with the loader for the next app, when the computer has not listened for
//! `QUIET`, or when `tools/usb_link.py leave` asks for it, or by the power key. The check mark records half a second for the
//! app itself, during which the computer hears silence.
#![no_std]
#![no_main]
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::text::Text;
use h92::microphone::{draw_sign, sign_is_due};
use h92::{embedded_graphics, prelude::*};

h92::entry!(main);
h92::about!("USB microphone");

const QUIET: Micros = Micros::from_secs(90);

fn draw(h: &mut H92, on: bool) {
    let text = if on { "The computer listens" } else { "Nobody listens" };
    let _ = h.screen.clear(Rgb565::BLACK);
    let style = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    let _ = Text::new(text, Point::new(20, 120), style).draw(&mut h.screen);
    let _ = draw_sign(&mut h.screen);
    let _ = h.screen.show();
}

fn main(mut h: H92) {
    h.usb.connect();
    let (mut on, mut since) = (false, Instant::now());
    draw(&mut h, on);
    while on || since.elapsed() < QUIET {
        match h.keys.poll() {
            Some(Event::Pressed(Key::Power)) => break,
            Some(Event::Pressed(Key::Ok)) => {
                let mut own = vec![0; 8000];
                let done = h.microphone.record(&mut own, 16_000);
                let whole = own.windows(17).all(|w| w[0] == w[16]);
                println!("own recording {done:?}, whole {whole}, high {:?}", own.iter().max());
            }
            _ => {}
        }
        if sign_is_due() {
            (on, since) = (!on, Instant::now());
            draw(&mut h, on);
            println!("{}", if on { "listening" } else { "silent" });
        }
    }
    h92::usb::restart_to_loader()
}
