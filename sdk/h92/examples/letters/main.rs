//! Shows text that comes by sound, from `tools/letters/page.html` on a computer. No cable is needed.
//!
//! It answers each frame that came whole with a confirmation, by sound that hardly anybody hears. It plays nothing else, and the
//! projector stays off. A yellow box: a frame is coming. A red one: it was damaged, and the computer sends it again. Each frame is
//! also printed. Power or `remote.py leave` ends it.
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
use code::{Heard, Player, Receiver};

h92::entry!(main);
h92::about!("Letters");

/// Of the confirmations: -40 dB of full scale, at this step of the volume
const AMPLITUDE: u32 = 328;
const VOLUME: u8 = 2;
/// From a frame to its confirmation
const GAP: Micros = Micros::from_millis(10 * code::GAP as u64);
const COLUMNS: usize = 16;
const ROWS: usize = 6;
const SIZE: Size = Size::new(20, 40);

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

/// The last rows of the text, and a box behind it.
fn show(screen: &mut Screen, rows: &[Vec<u8>], mark: Option<Rgb565>) {
    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    screen.clear(Rgb565::BLACK).ok();
    for (y, row) in rows.iter().enumerate() {
        if let Ok(text) = core::str::from_utf8(row) {
            Text::with_baseline(text, Point::new(0, 20 * y as i32), white, Baseline::Top)
                .draw(&mut Large(screen))
                .ok();
        }
    }
    if let Some(colour) = mark {
        // In the next free place; in the last one if the row is full
        let x = rows.last().map_or(0, |r| r.len().min(COLUMNS - 1)) as i32;
        let y = rows.len().saturating_sub(1) as i32;
        Rectangle::new(Point::new(20 * x + 3, 40 * y + 6), SIZE - Size::new(6, 12))
            .into_styled(PrimitiveStyle::with_fill(colour))
            .draw(screen)
            .ok();
    }
    screen.swap().ok();
}

/// Adds letters to the rows; the oldest rows go.
fn write(rows: &mut Vec<Vec<u8>>, letters: &[u8]) {
    for letter in letters {
        if *letter == b'\n' || rows.last().is_none_or(|r| r.len() == COLUMNS) {
            rows.push(vec![]);
        }
        if let Some(row) = rows.last_mut().filter(|_| *letter != b'\n') {
            row.push(*letter);
        }
    }
    let old = rows.len().saturating_sub(ROWS);
    rows.drain(..old);
}

fn main(mut h: H92) {
    h.projector.off();
    h.buttons.set_projector_buttons(false);
    h.sound.set_volume(VOLUME);
    h.sound.set_output_rate(code::RATE);
    usb::leave_for_home_when_asked();
    let mut rows = vec![b"Listening...".to_vec()];
    show(&mut h.screen, &rows, None);
    rows[0].clear();

    let mut listening = match h.microphone.listen(code::RATE) {
        Ok(listening) => listening,
        Err(e) => {
            println!("failed: the microphone does not start: {e:?}");
            usb::leave_for_home()
        }
    };
    let mut decoder = Box::new(code::Decoder::new(&code::TO_CAMERA, listening.millihertz()));
    let mut receiver = Receiver::default();
    // The confirmation to play, and when
    let mut answer: Option<(Player, Instant)> = None;
    let mut block = [0; 480];
    let (mut busy, mut second) = (Micros(0), Instant::now());
    println!("listens");
    while h.buttons.poll() != Some(Event::Pressed(Button::Power)) {
        let n = listening.read(&mut block);
        let start = Instant::now();
        let mut heard = None;
        decoder.add(&block[..n], |h| heard = Some(h));
        match heard {
            Some(Heard::Begin) => show(&mut h.screen, &rows, Some(Rgb565::YELLOW)),
            Some(Heard::Damaged) => {
                println!("damaged");
                show(&mut h.screen, &rows, Some(Rgb565::RED));
            }
            Some(Heard::Whole(frame)) => {
                let number = frame.number;
                if let Some((confirmation, letters)) = receiver.take(frame) {
                    let player = Player::new(&confirmation, &code::TO_COMPUTER, AMPLITUDE);
                    answer = Some((player, Instant::now()));
                    match letters {
                        Some(letters) => {
                            write(&mut rows, &letters);
                            println!("frame {number}: {:?}", String::from_utf8_lossy(&letters));
                        }
                        None => println!("frame {number}: again"),
                    }
                }
                show(&mut h.screen, &rows, None);
            }
            None => {}
        }
        // It does not hear itself
        if answer.is_some() || h.sound.is_playing() {
            decoder.ignore();
        }
        if let Some((mut player, _)) = answer.take_if(|(_, from)| from.elapsed() >= GAP) {
            h.sound.stream(move |out| player.fill(out));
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
    h.sound.stop_all();
    drop(listening);
    usb::leave_for_home()
}
