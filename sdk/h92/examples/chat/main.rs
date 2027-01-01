//! Sends and shows letters by sound, to and from `tools/letters/phone` on a phone or computer. No cable is needed.
//!
//! OK sends a random line; OK again stops it. Left and right: slower and faster. Up and down: the volume. It is the app's own:
//! the one in our firmware's settings has no part in it, and stays as it is. Nothing is played but for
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
use code::{Pace, Player, Told};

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
/// From 0.7 to 40 letters a second
const PACES: [Pace; 11] = [
    letters(120),
    letters(90),
    letters(60),
    letters(40),
    letters(30),
    letters(20),
    letters(15),
    letters(10),
    letters(5),
    stream(10),
    stream(5),
];
const fn letters(slot_ms: u32) -> Pace {
    Pace { slot_ms, stream: false }
}
const fn stream(slot_ms: u32) -> Pace {
    Pace { slot_ms, stream: true }
}
/// At 48000 the output stage's distortion comes back as tones that can be heard: the third harmonic of 18 to 21 kHz, less 48 kHz.
/// With twice as many samples it is above 33 kHz
const OUTPUT_RATE: u32 = 96_000;
/// How loud it can send: the amplitude, and the step of the output amplifier. In steps of 2.5 dB up to full scale at step 2, then
/// step by step up to 10, the loudest. How many dB one of those is, is not known
const VOLUMES: [(u32, u8); 20] = [
    (1382, 2),
    (1843, 2),
    (2457, 2),
    (3277, 2),
    (4369, 2),
    (5827, 2),
    (7770, 2),
    (10_362, 2),
    (13_817, 2),
    (18_426, 2),
    (24_571, 2),
    (code::CEILING, 2),
    (code::CEILING, 3),
    (code::CEILING, 4),
    (code::CEILING, 5),
    (code::CEILING, 6),
    (code::CEILING, 7),
    (code::CEILING, 8),
    (code::CEILING, 9),
    (code::CEILING, 10),
];
/// The 14th: a phone and a computer heard the ones above at most 3 dB louder, with more distortion
const FIRST_VOLUME: usize = 13;
/// How long the last tone is still in the room, or in the microphone's samples
const ECHO: Micros = Micros::from_millis(150);

/// Between two frames on the screen, at least: 40 letters may come in a second
const REDRAW: Micros = Micros::from_millis(100);

const COLUMNS: usize = 16;
const ROWS: usize = 5;
const SIZE: Size = Size::new(20, 40);
/// In place of a letter that was damaged
const DAMAGED: u8 = 0;

/// The letters that are kept
const KEPT: usize = 400;

/// Letters, and whether they were sent
type Letters = Vec<(u8, bool)>;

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
fn show(screen: &mut Screen, text: &Letters, pace: usize, volume: usize) {
    screen.clear(Rgb565::BLACK).ok();
    let mut rows: Vec<&[(u8, bool)]> = vec![];
    for line in text.split(|(l, _)| *l == b'\n') {
        // At least one row, for an empty line too
        rows.push(&line[..line.len().min(COLUMNS)]);
        rows.extend(line.chunks(COLUMNS).skip(1));
    }
    let old = rows.len().saturating_sub(ROWS);
    for (y, row) in rows[old..].iter().enumerate() {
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
    let Pace { slot_ms, stream } = PACES[pace];
    let kind = if stream { " stream" } else { "" };
    let settings = format!("{slot_ms} ms{kind}, volume {}/{}", volume + 1, VOLUMES.len());
    let style = MonoTextStyle::new(&FONT_10X20, Rgb565::YELLOW);
    Text::with_baseline(&settings, Point::new(4, 218), style, Baseline::Top)
        .draw(screen)
        .ok();
    screen.swap().ok();
}

fn main(mut h: H92) {
    h.projector.off();
    h.buttons.set_projector_buttons(false);
    let others = h.sound.volume();
    h.sound.set_output_rate(OUTPUT_RATE);
    usb::leave_for_home_when_asked();
    let (mut text, mut pace, mut volume) = (Letters::new(), 2, FIRST_VOLUME);
    h.sound.set_volume(VOLUMES[volume].1);
    show(&mut h.screen, &text, pace, volume);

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
    let (mut new, mut drawn) = (false, Instant::now());
    println!("listens");
    loop {
        let mut pressed = true;
        match h.buttons.poll() {
            Some(Event::Pressed(Button::Power)) => break,
            Some(Event::Pressed(Button::Shutter)) => pace = pace.saturating_sub(1),
            Some(Event::Pressed(Button::Right)) => pace = (pace + 1).min(PACES.len() - 1),
            Some(Event::Pressed(Button::Projector)) => volume = (volume + 1).min(VOLUMES.len() - 1),
            Some(Event::Pressed(Button::Left)) => volume = volume.saturating_sub(1),
            Some(Event::Pressed(Button::Ok)) => match line.take() {
                Some(line) => {
                    println!("stopped");
                    line.voice.stop();
                    text.push((b'\n', true));
                }
                None => {
                    let from = Instant::now();
                    // Any but the last one, by the time of the press
                    let next = from.as_micros() as usize % (LINES.len() - 1);
                    last = if next >= last { next + 1 } else { next };
                    let next = LINES[last];
                    println!("sends: {next}");
                    let sent = [next.as_bytes(), b"\n"].concat();
                    let mut player = Player::new(&sent, PACES[pace], VOLUMES[volume].0, OUTPUT_RATE);
                    line = Some(Line {
                        text: next,
                        voice: h.sound.stream(move |out| player.fill(out)),
                        from,
                        time: Micros::from_millis(PACES[pace].letter_ms() as u64),
                        shown: 0,
                    });
                    if text.last().is_some_and(|(l, _)| *l != b'\n') {
                        text.push((b'\n', true));
                    }
                }
            },
            _ => pressed = false,
        }
        if pressed {
            h.sound.set_volume(VOLUMES[volume].1);
            new = true;
        }
        if let Some(l) = &mut line {
            // The letters come up as they are sent
            let begun = (l.from.elapsed().0 / l.time.0) as usize + 1;
            for letter in l.text.bytes().take(begun).skip(l.shown) {
                text.push((letter, true));
                (l.shown, new) = (l.shown + 1, true);
            }
            if !l.voice.is_playing() {
                text.extend(l.text.bytes().skip(l.shown).map(|l| (l, true)));
                text.push((b'\n', true));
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
            decoder.add(&block[..n], |told| {
                new = true;
                let heard = match told {
                    Told::Letter(heard) => heard,
                    // It is deaf while it sends, so none of its own are among them
                    Told::Back(n) => {
                        println!("taken back: {n}");
                        return text.truncate(text.len().saturating_sub(n));
                    }
                };
                let name = match heard.letter {
                    Some(b'\n') => "new line".into(),
                    Some(letter) => String::from(letter as char),
                    None => "damaged".into(),
                };
                let (hz, tenth) = (heard.lowest / 10, heard.lowest % 10);
                println!(
                    "letter: {name}, from {hz}.{tenth} Hz, slots of {} ms{}",
                    heard.slot_ms,
                    if heard.stream { ", stream" } else { "" }
                );
                text.push((heard.letter.unwrap_or(DAMAGED), false));
            });
        }
        if new && drawn.elapsed() >= REDRAW {
            (new, drawn) = (false, Instant::now());
            while text.len() > KEPT {
                // A row
                let end = text.iter().take(COLUMNS + 1).position(|(l, _)| *l == b'\n');
                text.drain(..end.map_or(COLUMNS, |i| i + 1));
            }
            show(&mut h.screen, &text, pace, volume);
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
    sleep(Micros::from_millis(20));
    h.sound.set_volume(others);
    drop(listening);
    usb::leave_for_home()
}
