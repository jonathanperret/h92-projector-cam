//! What the check apps have found, line by line.
use embedded_graphics::mono_font::{ascii::FONT_8X13, MonoTextStyle};
use embedded_graphics::text::Text;
use h92::prelude::*;

/// The lines so far, on the screen and on the serial port.
pub struct Report(Vec<(Rgb565, String)>);

impl Report {
    pub fn new() -> Report {
        Report(vec![])
    }
    pub fn line(&mut self, h: &mut H92, colour: Rgb565, text: String) {
        println!("{text}");
        self.0.push((colour, text));
        h.screen.clear(Rgb565::BLACK).ok();
        // The last ones, as many as there is room for
        for ((colour, text), y) in self
            .0
            .iter()
            .skip(self.0.len().saturating_sub(16))
            .zip((14..).step_by(15))
        {
            let style = MonoTextStyle::new(&FONT_8X13, *colour);
            Text::new(text, Point::new(2, y), style).draw(&mut h.screen).ok();
        }
        h.screen.swap().ok();
    }
    pub fn result(&mut self, h: &mut H92, good: bool, text: String) {
        let (colour, mark) = match good {
            true => (Rgb565::GREEN, "ok"),
            false => (Rgb565::RED, "NO"),
        };
        self.line(h, colour, format!("{mark} {text}"));
    }
}
