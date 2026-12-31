//! Sends and shows letters by sound, to and from `tools/letters/phone` on a phone or computer. No cable is needed.
//!
//! OK sends a random line; OK again stops it. Left and right: slower and faster. Up and down: the volume. Nothing is played but for
//! OK. What it sends is grey, a letter that was damaged on the way is a red box. The projector stays off. What comes is also
//! printed. Power or `remote.py leave` ends it.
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
use code::Player;

h92::entry!(main);
h92::about!("Chat");

const LINES: [&str; 24] = [
    "THE CAT IS ON THE KEYBOARD",
    "DOLPHINS DO THIS ALL DAY",
    "CAN YOU HEAR ME NOW?",
    "THIS LINE TRAVELS BY AIR",
    "BATS WOULD LOVE THIS",
    "TEA IS READY, COME DOWN",
    "NO CABLE, NO WI-FI, NO PROBLEM",
    "THE MOON IS 384400 KM AWAY",
    "ONE SMALL BEEP FOR A PHONE",
    "WHO ATE THE LAST COOKIE?",
    "MEET ME AT 7:30 BY THE CLOCK",
    "IT WORKS ON MY MACHINE",
    "KEEP CALM AND WHISTLE",
    "2 + 2 = 4, MOST DAYS",
    "THE DOG HEARD THAT ONE",
    "PACK MY BOX WITH FIVE JUGS",
    "LE CHAT DORT SUR LE CLAVIER",
    "UN ANGE PASSE, SANS BRUIT",
    "QUI A MANGE LE FROMAGE ?",
    "IL PLEUT SUR LA VILLE",
    "RENDEZ-VOUS A 8 H AU CAFE",
    "LES CHAUVES-SOURIS ADORENT",
    "ENCORE UN PETIT MESSAGE",
    "LE TRAIN DE 9:42 EST PARTI",
];
/// Lengths of a slot in ms. This app receives those of 30 and more only
const SLOTS: [u32; 9] = [120, 90, 60, 40, 30, 20, 15, 10, 5];
/// The amplitudes from -30 dB of full scale, in steps of 2 dB, at this step of the volume
const AMPLITUDES: [u32; 11] = [1036, 1304, 1642, 2067, 2603, 3277, 4125, 5193, 6538, 8231, 10_362];
const VOLUME: u8 = 2;
/// How long the last tone is still in the room, or in the microphone's samples
const ECHO: Micros = Micros::from_millis(150);

const COLUMNS: usize = 16;
const ROWS: usize = 5;
const SIZE: Size = Size::new(20, 40);
/// In place of a letter that was damaged
const DAMAGED: u8 = 0;

/// A letter, and whether it was sent
type Row = Vec<(u8, bool)>;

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

struct Line {
    text: &'static str,
    voice: Voice,
    from: Instant,
    /// Of one letter
    time: Micros,
    /// How many letters are on the screen
    shown: usize,
}

/// The last rows of the text, and the settings.
fn show(screen: &mut Screen, rows: &[Row], pace: usize, volume: usize) {
    screen.clear(Rgb565::BLACK).ok();
    for (y, row) in rows.iter().enumerate() {
        for (x, (letter, own)) in row.iter().enumerate() {
            let at = Point::new(10 * x as i32, 20 * y as i32);
            if *letter == DAMAGED {
                Rectangle::new(at * 2 + Point::new(3, 6), SIZE - Size::new(6, 12))
                    .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
                    .draw(screen)
                    .ok();
            } else if let Ok(text) = core::str::from_utf8(&[*letter]) {
                let grey = Rgb565::new(15, 31, 15);
                let style = MonoTextStyle::new(&FONT_10X20, if *own { grey } else { Rgb565::WHITE });
                Text::with_baseline(text, at, style, Baseline::Top)
                    .draw(&mut Large(screen))
                    .ok();
            }
        }
    }
    let settings = format!("{} ms, {} dB", SLOTS[pace], 2 * volume as i32 - 30);
    let style = MonoTextStyle::new(&FONT_10X20, Rgb565::YELLOW);
    Text::with_baseline(&settings, Point::new(4, 218), style, Baseline::Top)
        .draw(screen)
        .ok();
    screen.swap().ok();
}

/// The oldest row goes when there are too many.
fn write(rows: &mut Vec<Row>, letter: u8, own: bool) {
    if letter == b'\n' || rows.last().is_none_or(|r| r.len() == COLUMNS) {
        rows.push(vec![]);
    }
    if let Some(row) = rows.last_mut().filter(|_| letter != b'\n') {
        row.push((letter, own));
    }
    if rows.len() > ROWS {
        rows.remove(0);
    }
}

fn main(mut h: H92) {
    h.projector.off();
    h.keys.set_projector_keys(false);
    h.sound.set_volume(VOLUME);
    h.sound.set_output_rate(code::RATE);
    usb::leave_for_home_when_asked();
    let (mut rows, mut pace, mut volume) = (vec![vec![]], 2, 0);
    show(&mut h.screen, &rows, pace, volume);

    let mut listening = match h.microphone.listen(code::RATE) {
        Ok(listening) => listening,
        Err(e) => {
            println!("failed: the microphone does not start: {e:?}");
            usb::leave_for_home()
        }
    };
    let mut decoder = Box::new(code::Decoder::new(listening.millihertz()));
    let mut block = [0; 480];
    let mut line: Option<Line> = None;
    let mut last = LINES.len();
    // When it hears again, after it has played
    let mut deaf: Option<Instant> = None;
    let (mut busy, mut second) = (Micros(0), Instant::now());
    println!("listens");
    loop {
        let mut new = true;
        match h.keys.poll() {
            Some(Event::Pressed(Key::Power)) => break,
            Some(Event::Pressed(Key::Shutter)) => pace = pace.saturating_sub(1),
            Some(Event::Pressed(Key::Right)) => pace = (pace + 1).min(SLOTS.len() - 1),
            Some(Event::Pressed(Key::Projector)) => volume = (volume + 1).min(AMPLITUDES.len() - 1),
            Some(Event::Pressed(Key::Left)) => volume = volume.saturating_sub(1),
            Some(Event::Pressed(Key::Ok)) => match line.take() {
                Some(line) => {
                    println!("stopped");
                    line.voice.stop();
                    write(&mut rows, b'\n', true);
                }
                None => {
                    let from = Instant::now();
                    // Any but the last one, by the time of the press
                    let next = from.as_micros() as usize % (LINES.len() - 1);
                    last = if next >= last { next + 1 } else { next };
                    let text = LINES[last];
                    println!("sends: {text}");
                    let sent = [text.as_bytes(), b"\n"].concat();
                    let mut player = Player::new(&sent, SLOTS[pace], AMPLITUDES[volume]);
                    line = Some(Line {
                        text,
                        voice: h.sound.stream(move |out| player.fill(out)),
                        from,
                        time: Micros::from_millis(Player::letter_ms(SLOTS[pace]) as u64),
                        shown: 0,
                    });
                    if rows.last().is_some_and(|r| !r.is_empty()) {
                        write(&mut rows, b'\n', true);
                    }
                }
            },
            _ => new = false,
        }
        if let Some(l) = &mut line {
            // The letters come up as they are sent
            let begun = (l.from.elapsed().0 / l.time.0) as usize + 1;
            for letter in l.text.bytes().take(begun).skip(l.shown) {
                write(&mut rows, letter, true);
                (l.shown, new) = (l.shown + 1, true);
            }
            if !l.voice.is_playing() {
                for letter in l.text.bytes().skip(l.shown) {
                    write(&mut rows, letter, true);
                }
                write(&mut rows, b'\n', true);
                (line, new) = (None, true);
            }
        }
        let n = listening.read(&mut block);
        let start = Instant::now();
        // It does not hear itself
        if h.sound.is_playing() {
            deaf = Some(Instant::now());
        }
        if deaf.is_some_and(|d| d.elapsed() >= ECHO) {
            deaf = None;
            decoder.restart();
        }
        if deaf.is_none() {
            decoder.add(&block[..n], |heard| {
                let name = match heard.letter {
                    Some(b'\n') => "new line".into(),
                    Some(letter) => String::from(letter as char),
                    None => "damaged".into(),
                };
                let (hz, tenth) = (heard.lowest / 10, heard.lowest % 10);
                println!("letter: {name}, from {hz}.{tenth} Hz, slots of {} ms", heard.slot_ms);
                write(&mut rows, heard.letter.unwrap_or(DAMAGED), false);
                new = true;
            });
        }
        if new {
            show(&mut h.screen, &rows, pace, volume);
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
