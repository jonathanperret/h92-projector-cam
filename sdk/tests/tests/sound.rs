//! The example `sound`: what comes out of the converter.
use h92_app_tests::{App, Silence, amplitude, elf, frequency, heard, run, section};
use h92emu::cpu::Memory;

const RATE: f64 = 16_000.0;
/// Codes of the keys
const RIGHT: u32 = 8;
const OK: u32 = 1;

const CONTROL: u32 = 0xC00E_0000;
const VOLUME: u32 = 0xC00E_002C;
const TIMER: u32 = 0xC002_0080;

fn first_tone(app: &mut App) {
    app.run(1.2);
    let tone = heard(&app.sound);
    assert!((frequency(tone, RATE) - 440.0).abs() < 1.0);
    let length = tone.len() as f64 / RATE;
    assert!((length - 0.5).abs() < 0.005, "{length} s");
    // Neither end clicks
    assert!(tone[0].abs() < 2000 && tone[tone.len() - 1].abs() < 2000);
    assert_eq!(app.m.bus.per.sound_rate(), Some(16_000));
    assert_eq!(app.m.bus.per.latched(VOLUME) & 63, 31);
}

#[test]
fn a_tone_and_then_rest() {
    let mut app = App::cold("sound");
    first_tone(&mut app);
    app.run(1.0);
    // The timer has stopped; the last stage is still on. And the watchdog is still fed
    assert_eq!(app.m.bus.per.latched(TIMER) & 0x2000, 0);
    assert_eq!(app.m.bus.per.latched(CONTROL) & 0x7F, 0x0F);
    app.sound.clear();
    app.run(5.0);
    assert!(app.sound.is_empty());
}

#[test]
fn after_the_stock_firmware() {
    first_tone(&mut App::after_stock_firmware("sound", false));
}

#[test]
fn a_chord_is_the_sum_of_its_tones() {
    let mut app = App::cold("sound");
    app.run(2.0);
    let chord = app.press(RIGHT, 1.0);
    let chord = heard(&chord);
    assert!((chord.len() as f64 / RATE - 0.6).abs() < 0.03);
    let middle = &chord[1600..8000];
    for hz in [523.0, 659.0, 784.0] {
        let a = amplitude(middle, hz, RATE);
        assert!((a - 8192.0).abs() < 400.0, "{hz} Hz: {a}");
    }
    assert!(amplitude(middle, 440.0, RATE) < 400.0);
}

/// The stream's square wave has no block missing or doubled.
#[test]
fn a_stream_has_no_gaps() {
    let mut app = App::cold("sound");
    app.run(2.0);
    let tune = app.press(OK, 1.5);
    let tune = heard(&tune);
    for (note, hz) in [262.0, 330.0].into_iter().enumerate() {
        let part = &tune[note * 8000 + 400..][..7200];
        assert!((frequency(part, RATE) - hz).abs() < 0.5);
        let half = (RATE / hz / 2.0).ceil() as usize;
        let longest = part.chunk_by(|a, b| a == b).map(<[i16]>::len).max().unwrap();
        assert!(longest <= half, "{longest}");
    }
}

/// With the feature `mute` the samples keep coming, all of them 0, at volume 0, and the analogue part stays as it was.
#[test]
fn a_muted_app_is_silent() {
    for mut app in [App::muted("sound"), App::after_stock_firmware("sound", true)] {
        let m = &mut app.m;
        let mut silence = Silence::from_now_on(m);
        // The volume that the stock firmware has left goes down in steps of 50 microseconds: every one is looked at
        for _ in 0..10_000 {
            if silence.volume == 0 {
                break;
            }
            run(m, 0.0001);
            silence.check(m);
        }
        assert_eq!(silence.volume, 0);
        for step in 0..300 {
            // The first tone, then the keys: chord, tune, blow, tone, engine
            let key = [RIGHT, OK, 12, 7, 2][step / 60];
            m.hold((step % 60 > 40).then_some(key));
            run(m, 0.02);
            silence.check(m);
        }
        assert!(silence.samples > 60_000, "{}", silence.samples);
    }
}

/// The check that the test of DOOM uses does notice a sound.
#[test]
#[should_panic]
fn silence_is_told_from_a_sound() {
    let mut app = App::cold("sound");
    let mut silence = Silence::from_now_on(&mut app.m);
    app.m.run_for(1.0);
    silence.check(&mut app.m);
}

/// An app that plays nothing writes nothing to the output, but to end a sound of the stock firmware.
#[test]
fn a_quiet_app_leaves_the_output_alone() {
    let mut app = App::cold("hello");
    app.run(1.0);
    assert_eq!(app.output_writes(), []);
    let mut app = App::after_stock_firmware("hello", false);
    app.run(1.0);
    assert_eq!(app.output_writes(), []);
    assert_eq!(app.m.bus.per.latched(TIMER) & 0x2000, 0);

    // Should the loader leave a sound of the stock firmware unended, the volume goes down one step at a time
    let mut app = App::after_stock_firmware("hello", false);
    let volume = 31;
    for (register, value) in [(CONTROL, 0xB80F), (VOLUME, volume), (TIMER, 0x2060)] {
        app.m.bus.write32(register, value);
    }
    app.m.bus.log.entries.clear();
    app.run(1.0);
    assert_eq!(app.m.bus.per.latched(VOLUME) & 0x3F, 0);
    assert_eq!(app.m.bus.per.latched(TIMER) & 0x2000, 0);
    let entries = app.m.bus.log.entries.iter();
    let written = entries.filter(|((a, write, ..), _)| *write && (0xC00E_0000..0xC00E_0040).contains(a));
    let written: Vec<_> = written.map(|((a, ..), e)| (*a, e.values[0] & 0x3F, e.count)).collect();
    assert_eq!(written, [(VOLUME, volume - 1, volume as u64)]);
}

#[test]
fn the_file_says_whether_it_is_muted() {
    assert_eq!(section(&elf("hello", true), ".h92.sound"), Some(&b"mute"[..]));
    assert_eq!(section(&elf("hello", false), ".h92.sound"), Some(&b"sound"[..]));
}
