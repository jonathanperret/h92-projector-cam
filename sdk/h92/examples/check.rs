//! Checks the drivers on the camera itself, without a sound: each line says what came out and what it should be.
//! It writes nothing to the flash and does not set the clock. An alarm that was set in the power unit is forgotten until
//! the stock firmware starts. Any key ends it.
//!
//! **Speak or hum while it says so**, to see whether the microphone hears.
#![no_std]
#![no_main]
use core::cell::Cell;
use critical_section::Mutex;
use embedded_graphics::mono_font::{ascii::FONT_8X13, MonoTextStyle};
use embedded_graphics::text::Text;
use embedded_hal::i2c::I2c;
use h92::chip::i2c::I2cError;
use h92::prelude::*;
use h92::sensor;

h92::entry!(main);

const RATE: u32 = 16_000;

/// The lines so far, on the screen and on the serial port.
struct Report(Vec<(Rgb565, String)>);

impl Report {
    fn line(&mut self, h: &mut H92, colour: Rgb565, text: String) {
        println!("{text}");
        self.0.push((colour, text));
        h.screen.clear(Rgb565::BLACK).ok();
        for ((colour, text), y) in self.0.iter().zip((14..).step_by(15)) {
            let style = MonoTextStyle::new(&FONT_8X13, *colour);
            Text::new(text, Point::new(2, y), style).draw(&mut h.screen).ok();
        }
        h.screen.swap().ok();
    }
    fn result(&mut self, h: &mut H92, good: bool, text: String) {
        let (colour, mark) = match good {
            true => (Rgb565::GREEN, "ok"),
            false => (Rgb565::RED, "NO"),
        };
        self.line(h, colour, format!("{mark} {text}"));
    }
}

static CALLS: Mutex<[Cell<u32>; 3]> = Mutex::new([const { Cell::new(0) }; 3]);

fn called<const N: usize>() {
    critical_section::with(|cs| {
        let calls = &CALLS.borrow(cs)[N];
        calls.set(calls.get() + 1);
    })
}

/// Three timers, each with another source, against timer 0.
fn timers(h: &mut H92, report: &mut Report) {
    let [a, b, c] = &mut h.timers;
    let started =
        a.at_hz(1000, called::<0>).is_ok() & b.at_hz(100, called::<1>).is_ok() & c.at_hz(8, called::<2>).is_ok();
    sleep(Micros::from_millis(1050));
    for timer in [a, b, c] {
        timer.stop();
    }
    let n = critical_section::with(|cs| CALLS.borrow(cs).each_ref().map(Cell::get));
    let good = started && n[0].abs_diff(1050) < 3 && n[1].abs_diff(105) < 2 && n[2] == 8;
    report.result(h, good, format!("timers {n:?}: 1050 105 8"));
}

fn clock(h: &mut H92, report: &mut Report) {
    let now = h.clock.now();
    let text = now.map_or_else(|e| format!("date {e:?}"), |t| format!("date {t}: is it right?"));
    report.result(h, now.is_ok(), text);
    let running = h.clock.time_of_day().is_running();
    let (hour, minute, second) = h.clock.time_of_day().time();
    let close = h.clock.now().is_ok_and(|t| {
        let of_day = |h: u8, m: u8, s: u8| h as i32 * 3600 + m as i32 * 60 + s as i32;
        (of_day(t.hour, t.minute, t.second) - of_day(hour, minute, second)).abs() < 3
    });
    let text = format!("RTC {hour:02}:{minute:02}:{second:02}, on {running}: the same");
    report.result(h, running && close, text);

    // From one second's start to that of the third after it, and an alarm on the way
    let second_of = |h: &mut H92| h.clock.now().map_or(0, |t| t.seconds());
    let next = |h: &mut H92| {
        let (from, start) = (second_of(h), Instant::now());
        while second_of(h) == from && start.elapsed() < Micros::from_secs(2) {}
        (second_of(h), Instant::now())
    };
    let (from, start) = next(h);
    let set = h.clock.set_alarm(DateTime::from_seconds(from + 2));
    let mut rang = None;
    while start.elapsed() < Micros::from_millis(2500) {
        if rang.is_none() && h.clock.rang() {
            rang = Some(start.elapsed().as_millis());
        }
    }
    let ms = (next(h).1 - start).as_millis();
    report.result(h, ms.abs_diff(3000) < 30, format!("3 seconds in {ms} ms: 3000"));
    let good = set.is_ok() && rang.is_some_and(|ms| ms.abs_diff(2000) < 30);
    report.result(h, good, format!("alarm {rang:?} ms: 2000"));
    let cleared = h.clock.clear_alarm();
    if cleared.is_err() {
        report.result(h, false, format!("alarm off: {cleared:?}"));
    }
}

fn i2c(h: &mut H92, report: &mut Report) {
    let nobody = h.i2c.write(0x10, &[]);
    let good = matches!(nobody, Err(I2cError::NoAcknowledge(_)));
    report.result(
        h,
        good,
        format!(
            "I2C 0x20 {}",
            if good { "no answer: right" } else { "not as it should" }
        ),
    );
    let before = sensor::is_awake(&mut h.i2c);
    let mut result = sensor::awaken(&mut h.i2c);
    let mut id = [0; 3];
    for (value, register) in id.iter_mut().zip(0x09..) {
        result = result.and(
            h.i2c
                .write_read(sensor::ADDRESS, &[register], core::slice::from_mut(value)),
        );
    }
    let text = match result {
        Ok(()) => format!("sensor {id:02x?}: 01, 08, 48"),
        Err(e) => format!("sensor {e:?}"),
    };
    report.result(h, id == [1, 8, 0x48], text);
    report.line(h, Rgb565::WHITE, format!("   answered before it was woken: {before}"));
}

fn microphone(h: &mut H92, report: &mut Report) {
    report.line(h, Rgb565::YELLOW, String::from(">> hum steadily, until the next line"));
    sleep(Micros::from_secs(1));
    let mut samples = vec![0i16; RATE as usize];
    for gain in [15, 4, 31] {
        h.microphone.set_gain(gain);
        let start = Instant::now();
        let result = h.microphone.record(&mut samples, RATE);
        let ms = start.elapsed().as_millis();
        let (low, high) = samples
            .iter()
            .fold((i16::MAX, i16::MIN), |(l, h), s| (l.min(*s), h.max(*s)));
        let mean = samples.iter().map(|s| *s as i64).sum::<i64>() / RATE as i64;
        // Samples that are wrongly taken as signed jump from one end to the other
        let jumps = samples.windows(2).filter(|w| w[0].abs_diff(w[1]) > 40_000).count();
        // A buffer that is given twice, or not filled
        let twice = samples.chunks(160).collect::<Vec<_>>();
        let twice = twice.windows(3).filter(|b| b[0] == b[2] || b[0] == b[1]).count();
        let good = result.is_ok() && ms.abs_diff(1003) < 30 && high > low;
        report.result(
            h,
            good,
            format!(
                "mic gain {gain}: {ms} ms: 1003 {}",
                if result.is_err() { "TimedOut" } else { "" }
            ),
        );
        report.line(
            h,
            Rgb565::WHITE,
            format!("   {low} to {high}, mean {mean}, {jumps} j, {twice} t"),
        );
    }
    h.microphone.set_gain(15);
}

fn main(mut h: H92) {
    let mut report = Report(vec![]);
    timers(&mut h, &mut report);
    clock(&mut h, &mut report);
    i2c(&mut h, &mut report);
    microphone(&mut h, &mut report);
    report.line(&mut h, Rgb565::YELLOW, String::from("done: any key"));
    h.keys.wait();
}
