//! Projects what the program in `display/` sends: the picture of a display that macOS believes to be there. It plays the
//! sound that comes with it.
//!
//! It only receives and shows: the pictures come in the panel's own format. Each starts with the projector's refresh, so
//! none is torn there; of those that come between two refreshes the newest is shown. Power ends it, and the menu that
//! it was started from comes back.
#![no_std]
#![no_main]
use embedded_graphics::mono_font::{ascii::FONT_10X20, ascii::FONT_6X13, MonoTextStyle};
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

/// While no picture comes: the state of the reception too, for whoever looks for the reason
fn say(h: &mut H92, state: h92::usb::State) {
    const NAMES: [&str; 12] = [
        "begins",
        "cancels",
        "left",
        "piece",
        "filled",
        "received",
        "EP12DMA",
        "EP12_CTRL",
        "IRQ_FLAG",
        "IRQ_ENABLE",
        "UDLCIF",
        "UDLCIE",
    ];
    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    h.screen.clear(Rgb565::BLACK).ok();
    let small = MonoTextStyle::new(&FONT_6X13, Rgb565::WHITE);
    Text::new("Waiting for the computer", Point::new(20, 40), white)
        .draw(&mut h.screen)
        .ok();
    for (i, (name, value)) in NAMES.iter().zip(state).enumerate() {
        let place = Point::new(20 + 150 * (i as i32 / 6), 100 + 20 * (i as i32 % 6));
        Text::new(&format!("{name} {value:#x}"), place, small)
            .draw(&mut h.screen)
            .ok();
    }
    h.screen.show().unwrap();
}

fn main(mut h: H92) {
    let mut pictures = h.usb.pictures();
    // Low: the computer's volume comes on top
    h.sound.set_volume(2);
    pictures.play_on(&mut h.sound);
    println!("main: USB connected");
    say(&mut h, pictures.state());
    println!("main: first text given to the screen");
    h.screen.follow_projector(true);
    say(&mut h, pictures.state());
    println!("main: second text, with the projector's refresh");
    let mut said = Instant::now();
    let mut show: Option<Show> = None;
    while h.buttons.poll() != Some(Event::Pressed(Button::Power)) {
        if !h.screen.is_busy() && pictures.next(&mut h.screen) {
            h.screen.swap().unwrap();
            let s = show.get_or_insert_with(|| Show::new(pictures.received() - 1));
            (s.shown, s.last) = (s.shown + 1, Instant::now());
        } else if !pictures.are_coming() {
            if let Some(s) = show.take() {
                let (come, time) = (pictures.received() - s.before, s.last - s.start);
                println!("{} pictures shown of {come}, in {} ms", s.shown, time.as_millis());
            }
            if said.elapsed() > Micros::from_millis(500) {
                say(&mut h, pictures.state());
                said = Instant::now();
            }
        }
    }
    h92::usb::leave_for_home()
}
