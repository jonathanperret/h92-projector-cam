//! Date and time. The check mark sets an alarm 3 seconds ahead, which lights the blue LED; the triangles set the clock an
//! hour back or forward. The power button ends it.
#![no_std]
#![no_main]
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::text::Text;
use h92::clock::ClockError;
use h92::prelude::*;

h92::entry!(main);

const HOUR: u64 = 3600;
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

fn later(t: DateTime, seconds: u64) -> DateTime {
    DateTime::from_seconds(t.seconds() + seconds)
}

fn press(h: &mut H92, button: Button) -> Result<(), ClockError> {
    let now = h.clock.now()?;
    match button {
        Button::Left => h.clock.set(DateTime::from_seconds(now.seconds() - HOUR)),
        Button::Right => h.clock.set(later(now, HOUR)),
        Button::Ok => {
            h.led.set(false);
            h.clock.set_alarm(later(now, 3))
        }
        _ => Ok(()),
    }
}

fn main(mut h: H92) {
    h.led.set(false);
    let mut shown = String::new();
    loop {
        match h.buttons.poll() {
            Some(Event::Pressed(Button::Power)) => return,
            Some(Event::Pressed(button)) => {
                if let Err(e) = press(&mut h, button) {
                    println!("{button:?}: {e:?}");
                }
            }
            _ => {}
        }
        if h.clock.rang() {
            h.led.set(true);
            println!("alarm");
        }
        let text = match h.clock.now() {
            Ok(t) => format!("{} {t}", DAYS[t.weekday() as usize]),
            Err(e) => format!("no date: {e:?}"),
        };
        if text != shown {
            let (hour, minute, second) = h.clock.time_of_day().time();
            println!("{text}, time of day {hour:02}:{minute:02}:{second:02}");
            let style = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
            h.screen.clear(Rgb565::BLACK).ok();
            Text::new(&text, Point::new(20, 120), style).draw(&mut h.screen).ok();
            h.screen.swap().unwrap();
            shown = text;
        }
    }
}
