//! Projects what the program in `display/` sends: the picture of a display that macOS believes to be there.
//!
//! It only receives and shows: the pictures come in the panel's own format. Each starts with the projector's refresh, so
//! none is torn there; of those that come between two refreshes the newest is shown. Power ends it.
#![no_std]
#![no_main]
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::text::Text;
use h92::embedded_graphics;
use h92::prelude::*;

h92::entry!(main);
h92::about!("Display");

/// What is told of the pictures once they have ended
struct Show {
    /// Pictures that had come earlier
    before: u32,
    shown: u32,
    start: Instant,
    last: Instant,
}
impl Show {
    fn new(before: u32) -> Show {
        let now = Instant::now();
        Show {
            before,
            shown: 0,
            start: now,
            last: now,
        }
    }
}

fn say(h: &mut H92, text: &str) {
    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    h.screen.clear(Rgb565::BLACK).ok();
    Text::new(text, Point::new(20, 120), white).draw(&mut h.screen).ok();
    h.screen.show().unwrap();
}

fn main(mut h: H92) {
    const WAITING: &str = "Waiting for the computer";
    let mut pictures = h.usb.pictures();
    h.screen.follow_projector(true);
    say(&mut h, WAITING);
    let mut show: Option<Show> = None;
    while h.keys.poll() != Some(Event::Pressed(Key::Power)) {
        if !h.screen.is_busy() && pictures.next(&mut h.screen) {
            h.screen.swap().unwrap();
            let s = show.get_or_insert_with(|| Show::new(pictures.received() - 1));
            (s.shown, s.last) = (s.shown + 1, Instant::now());
        } else if !pictures.are_coming() {
            if let Some(s) = show.take() {
                let (come, time) = (pictures.received() - s.before, s.last - s.start);
                println!("{} pictures shown of {come}, in {} ms", s.shown, time.as_millis());
                say(&mut h, WAITING);
            }
        }
    }
    h.projector.off();
    h92::usb::restart_to_loader()
}
