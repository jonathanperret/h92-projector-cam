//! Timers: one makes the blue LED blink, another counts. The power button ends it.
#![no_std]
#![no_main]
use core::cell::{Cell, RefCell};
use critical_section::Mutex;
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::text::Text;
use h92::lamp::Led;
use h92::prelude::*;

h92::entry!(main);

/// What the interrupts use is shared with them this way
static LED: Mutex<RefCell<Option<(Led, bool)>>> = Mutex::new(RefCell::new(None));
static MILLISECONDS: Mutex<Cell<u32>> = Mutex::new(Cell::new(0));

fn blink() {
    critical_section::with(|cs| {
        if let Some((led, on)) = LED.borrow(cs).borrow_mut().as_mut() {
            *on = !*on;
            led.set(*on)
        }
    })
}
fn count() {
    critical_section::with(|cs| MILLISECONDS.borrow(cs).set(MILLISECONDS.borrow(cs).get() + 1))
}

fn main(h: H92) {
    let H92 {
        mut screen,
        mut buttons,
        led,
        timers: [mut slow, mut fast, _],
        ..
    } = h;
    critical_section::with(|cs| LED.borrow(cs).replace(Some((led, false))));
    slow.every(Micros::from_millis(500), blink).expect("within its range");
    fast.at_hz(1000, count).expect("within its range");
    let style = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    while !matches!(buttons.poll(), Some(Event::Pressed(Button::Power))) {
        let ms = critical_section::with(|cs| MILLISECONDS.borrow(cs).get());
        screen.clear(Rgb565::BLACK).ok();
        Text::new(
            &format!("{}.{:03} s", ms / 1000, ms % 1000),
            Point::new(100, 120),
            style,
        )
        .draw(&mut screen)
        .ok();
        screen.swap().unwrap();
    }
}
