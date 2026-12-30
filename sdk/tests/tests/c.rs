//! Apps in C.
use h92_app_tests::{frequency, heard, App};

#[test]
fn the_c_library_works() {
    let mut app = App::in_c("tests/selftest.c");
    app.run(3.0);
    let m = app.m;
    assert!(m.serial().contains("all is well"), "{}", m.serial());
    // The last thing it does, on purpose
    assert!(m.serial().contains("was freed before"), "{}", m.serial());
    let [red, green, _] = m.bus.screen.pixel(300, 200);
    assert!(red > 100 && green == 0, "the message is not on the screen");
}

#[test]
fn hello_shows_keys_and_ends() {
    let mut app = App::in_c("examples/hello.c");
    app.run(0.5);
    assert_eq!(app.m.bus.screen.pixel(50, 190), [255, 0, 0]);
    app.press(7, 0.3);
    let said = app.m.serial();
    assert!(said.contains("Left pressed\r\nLeft held for "), "{said}");
}

#[test]
fn a_tone_and_a_stream() {
    let mut app = App::in_c("examples/sound.c");
    app.run(1.0);
    assert!((frequency(heard(&app.sound), 16_000.0) - 440.0).abs() < 1.0);
    let scale = app.press(8, 1.5);
    let scale = heard(&scale);
    let length = scale.len() as f64 / 16_000.0;
    assert!((length - 0.8).abs() < 0.02, "{length} s");
    assert!(frequency(&scale[scale.len() - 1500..], 16_000.0) > 500.0);
}

#[test]
fn a_muted_app_in_c_is_silent() {
    let mut app = App::in_c_muted("examples/sound.c");
    app.run(1.0);
    app.press(1, 0.5);
    app.run(0.1);
    assert!(app.sound.iter().all(|s| *s == 0));
    // The output's volume
    assert_eq!(app.m.bus.per.latched(0xC00E_002C) & 63, 0);
}
