//! Plays short, very quiet tones of 15 to 22 kHz, and records, as `tools/sweep/sweep.py` on the computer asks: can the
//! two exchange data by sound that nobody hears? `tools/modem/modem.py` uses it as a recorder, of 10 s at most.
//!
//! It plays nothing by itself. Each tone ends by itself after a second at most, earlier if the computer goes away, and none
//! is louder than [`tones::CEILING`] at the volume [`VOLUME`]. The projector stays off. `remote.py leave`, Power, or a
//! minute without a request end the app.
//!
//! Requests are lines of text (`h.usb.read`), answers what the app prints. The recorded samples stay in the memory, where
//! the computer reads them (requests `0x14` and `0x15` of the link).
#![no_std]
#![no_main]
extern crate alloc;
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::text::Text;
use h92::embedded_graphics;
use h92::prelude::*;
use h92::usb;
use tones::{Command, Lines, MOST, RATE};

mod tones;

h92::entry!(main);
h92::about!("Sweep");

/// Of 10. Nothing here changes it
const VOLUME: u8 = 2;
const IDLE: Micros = Micros::from_secs(60);
/// Samples left out at the start of a recording, 50 ms: the converter has just been switched on
const SETTLE: usize = 2400;

fn main(mut h: H92) {
    h.projector.off();
    h.buttons.set_projector_buttons(false);
    usb::leave_for_home_when_asked();
    h.sound.set_volume(VOLUME);
    h.sound.set_output_rate(RATE);
    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    h.screen.clear(Rgb565::BLACK).ok();
    Text::new("Sweep: quiet tones\n\nPower ends it", Point::new(20, 60), white)
        .draw(&mut h.screen)
        .ok();
    h.screen.show().unwrap();

    let mut samples = vec![0; MOST];
    let mut lines = Lines::default();
    let (mut asked, mut said) = (Instant::now(), Instant::now());
    while asked.elapsed() < IDLE && h.buttons.poll() != Some(Event::Pressed(Button::Power)) {
        if !usb::is_connected() {
            h.sound.stop_all();
        }
        // By this the computer knows the app, before it asks for anything
        if said.elapsed() > Micros::from_millis(500) {
            println!("sweep 1 ready");
            said = Instant::now();
        }
        let mut byte = [0];
        while h.usb.read(&mut byte) == 1 {
            let Some(line) = lines.add(byte[0]) else { continue };
            match Command::of(&line) {
                Some(Command::Tone { hz, amplitude, ms }) => {
                    h.sound.stop_all();
                    let tone = tones::tone(hz, amplitude, ms);
                    h.sound.play(tone, RATE);
                    println!("tone {hz} {amplitude} {ms}");
                }
                Some(Command::Record(n)) => record(&mut h, &mut samples[..n]),
                Some(Command::Quiet) => {
                    h.sound.stop_all();
                    println!("quiet");
                }
                None => println!("refused"),
            }
            asked = Instant::now();
        }
    }
    usb::leave_for_home()
}

/// Fills `samples`, and says where they are and what they are like.
fn record(h: &mut H92, samples: &mut [i16]) {
    let mut listening = match h.microphone.listen(RATE) {
        Ok(listening) => listening,
        Err(e) => return println!("failed: the microphone does not start: {e:?}"),
    };
    println!("recording");
    let (mut settle, mut n, mut last) = (SETTLE, 0, Instant::now());
    while n < samples.len() {
        let new = if settle > 0 {
            let most = settle.min(samples.len());
            let new = listening.read(&mut samples[..most]);
            settle -= new;
            new
        } else {
            let new = listening.read(&mut samples[n..]);
            n += new;
            new
        };
        if new > 0 {
            last = Instant::now();
        } else if last.elapsed() > Micros::from_millis(200) {
            return println!("failed: no samples come from the microphone");
        }
        if !usb::is_connected() {
            h.sound.stop_all();
            return;
        }
    }
    let (lost, rate) = (listening.lost(), listening.millihertz());
    drop(listening);
    let (low, high) = samples
        .iter()
        .fold((i16::MAX, i16::MIN), |(l, h), s| (l.min(*s), h.max(*s)));
    let mean = samples.iter().map(|s| *s as i64).sum::<i64>() / samples.len() as i64;
    let (at, crc) = (samples.as_ptr() as usize, tones::crc32(samples));
    println!("recorded {at} {n} {rate} {lost} {low} {high} {mean} {crc}");
}
