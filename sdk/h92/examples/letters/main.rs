//! Shows letters that come by sound, from `tools/letters/letters.py` or `page.html` on a computer. No cable is needed. It finds
//! the frequency and the speed by itself.
//!
//! It plays nothing, and the projector stays off. A red box is a letter that was damaged on the way. Each letter is also printed.
//! Power or `remote.py leave` ends it.
#![no_std]
#![no_main]
extern crate alloc;
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::{Baseline, Text};
use h92::embedded_graphics;
use h92::prelude::*;
use h92::usb;

mod code;

h92::entry!(main);
h92::about!("Letters");

const RATE: u32 = 48_000;
const COLUMNS: usize = 16;
const ROWS: usize = 6;
/// On the screen; in place of a letter that was damaged
const SIZE: Size = Size::new(20, 40);
const DAMAGED: u8 = 0;

/// The screen with pixels of twice the size.
struct Large<'a>(&'a mut Screen);
impl Dimensions for Large<'_> {
    fn bounding_box(&self) -> Rectangle {
        Rectangle::new(Point::zero(), Size::new(160, 120))
    }
}
impl DrawTarget for Large<'_> {
    type Color = Rgb565;
    type Error = <Screen as DrawTarget>::Error;
    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb565>>>(&mut self, pixels: I) -> Result<(), Self::Error> {
        let four = |Pixel(p, colour)| {
            [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| Pixel(Point::new(2 * p.x + x, 2 * p.y + y), colour))
        };
        self.0.draw_iter(pixels.into_iter().flat_map(four))
    }
}

/// The last rows of the text.
fn show(screen: &mut Screen, rows: &[Vec<u8>]) {
    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    screen.clear(Rgb565::BLACK).ok();
    for (y, row) in rows.iter().enumerate() {
        for (x, letter) in row.iter().enumerate() {
            let at = Point::new(10 * x as i32, 20 * y as i32);
            if *letter == DAMAGED {
                Rectangle::new(at * 2 + Point::new(3, 6), SIZE - Size::new(6, 12))
                    .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
                    .draw(screen)
                    .ok();
            } else if let Ok(text) = core::str::from_utf8(&[*letter]) {
                Text::with_baseline(text, at, white, Baseline::Top)
                    .draw(&mut Large(screen))
                    .ok();
            }
        }
    }
    screen.swap().ok();
}

fn main(mut h: H92) {
    h.projector.off();
    h.keys.set_projector_keys(false);
    usb::leave_for_home_when_asked();
    let mut rows = vec![b"Listening...".to_vec()];
    show(&mut h.screen, &rows);
    rows[0].clear();

    let mut listening = match h.microphone.listen(RATE) {
        Ok(listening) => listening,
        Err(e) => {
            println!("failed: the microphone does not start: {e:?}");
            usb::leave_for_home()
        }
    };
    let mut decoder = Box::new(code::Decoder::new(listening.millihertz()));
    let mut block = [0; 480];
    let (mut busy, mut second) = (Micros(0), Instant::now());
    println!("listens");
    while h.keys.poll() != Some(Event::Pressed(Key::Power)) {
        let n = listening.read(&mut block);
        let (mut new, start) = (false, Instant::now());
        decoder.add(&block[..n], |heard| {
            new = true;
            let letter = heard.letter;
            let name = match letter {
                Some(b'\n') => "new line".into(),
                Some(letter) => String::from(letter as char),
                None => "damaged".into(),
            };
            let (hz, tenth) = (heard.lowest / 10, heard.lowest % 10);
            println!("letter: {name}, from {hz}.{tenth} Hz, slots of {} ms", heard.slot_ms);
            if letter == Some(b'\n') || rows.last().is_none_or(|r| r.len() == COLUMNS) {
                rows.push(vec![]);
            }
            if let Some(row) = rows.last_mut().filter(|_| letter != Some(b'\n')) {
                row.push(letter.unwrap_or(DAMAGED));
            }
            if rows.len() > ROWS {
                rows.remove(0);
            }
        });
        if new {
            show(&mut h.screen, &rows);
        }
        if n > 0 {
            busy = Micros(busy.0 + start.elapsed().0);
        }
        let passed = second.elapsed();
        if passed >= Micros::from_secs(1) {
            println!("load {} %, {} samples lost", 100 * busy.0 / passed.0, listening.lost());
            (busy, second) = (Micros(0), Instant::now());
        }
    }
    drop(listening);
    usb::leave_for_home()
}
