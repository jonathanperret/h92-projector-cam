//! Text, colours, buttons, battery, projector: the first app to try.
#![no_std]
#![no_main]
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use h92::prelude::*;

h92::entry!(main);

fn main(mut h: H92) {
    println!("hello from Rust, {} KiB of heap free", h92::heap_free() / 1024);
    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    let colours = [Rgb565::RED, Rgb565::GREEN, Rgb565::BLUE, Rgb565::YELLOW];
    let mut last = String::from("press a button");
    let start = Instant::now();
    let mut pictures = 0u32;
    loop {
        while let Some(event) = h.buttons.poll() {
            last = format!("{event:?}");
            println!("{last}");
            match event {
                // On the press: Power with it switches the projector too, and the two agree
                Event::Pressed(Button::Projector) => h.projector.toggle(),
                Event::Released(Button::Power, _) => return,
                _ => {}
            }
        }
        let t = start.elapsed().as_millis();
        h.screen.clear(Rgb565::BLACK).ok();
        for (i, c) in colours.iter().enumerate() {
            let at = Point::new(20 + 70 * i as i32, 170);
            let size = Size::new(60, 50);
            Rectangle::new(at, size)
                .into_styled(PrimitiveStyle::with_fill(*c))
                .draw(&mut h.screen)
                .ok();
        }
        let rate = pictures as u64 * 1000 / t.max(1);
        let lines = format!(
            "Hello from Rust!\n{last}\nbattery {} {:?}\n{} s, {rate} pictures/s",
            h.buttons.battery_raw(),
            h.buttons.battery_level(),
            t / 1000,
        );
        Text::new(&lines, Point::new(20, 40), white).draw(&mut h.screen).ok();
        h.screen.swap().unwrap();
        pictures += 1;
    }
}
