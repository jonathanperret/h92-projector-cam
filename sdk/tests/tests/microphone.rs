//! The example `microphone`: the emulator's room has a tone of 1000 Hz.
use h92_app_tests::{App, frequency, heard};

const OK: u32 = 1;
const PACE: u32 = 0xD000_0070;

/// A second is recorded in a second, has the tone in it, whole, and is played.
#[test]
fn records_the_tone() {
    let mut app = App::cold("microphone");
    app.run(1.0);
    let played = app.press(OK, 3.0);
    let printed = app.m.serial();
    let line = printed.lines().find(|l| l.starts_with("recorded")).expect(&printed);
    let numbers: Vec<u32> = line
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .collect();
    let [ms, swing, hz] = numbers[..] else { panic!("{line}") };
    assert!((990..1060).contains(&ms), "{line}");
    assert_eq!(swing, 2 * 8192);
    assert!((998..=1000).contains(&hz), "{line}");
    let played = heard(&played);
    assert!((frequency(played, 16_000.0) - 1000.0).abs() < 0.01);
    assert!((played.len() as i32 - 16_000).abs() < 20);
    // No sample is missing or doubled: the tone comes back every 16 samples
    assert!(played.windows(17).all(|w| w[0] == w[16]));
}

#[test]
fn rests_when_nobody_listens() {
    let mut app = App::after_stock_firmware("sound", true);
    app.run(1.0);
    assert_eq!(app.m.bus.per.latched(PACE) & 0x400, 0);
}
