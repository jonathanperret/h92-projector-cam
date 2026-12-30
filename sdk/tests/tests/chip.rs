//! I2C and timers, by their examples, and the example `check` as a whole.
use h92_app_tests::App;
use h92emu::periph::rtc::{counter_seconds, parse_date};

#[test]
fn the_sensor_says_its_number() {
    for mut app in [App::cold("sensor"), App::after_stock_firmware("sensor", true)] {
        app.run(1.0);
        let printed = app.m.serial();
        assert!(printed.contains("image sensor: [01, 08, 48]"), "{printed}");
    }
}

#[test]
fn a_timer_blinks_the_led() {
    let mut app = App::cold("timers");
    let mut changes = 0;
    let mut lit = app.m.bus.per.blue_led();
    for _ in 0..305 {
        app.run(0.01);
        let now = app.m.bus.per.blue_led();
        changes += (now != lit) as u32;
        lit = now;
    }
    assert!((5..=6).contains(&changes), "{changes}");
}

/// Every line good, and the sound output never touched.
#[test]
fn check_finds_all_right() {
    let mut app = App::after_stock_firmware("check", true);
    app.m
        .bus
        .per
        .pmu
        .set_seconds(counter_seconds(parse_date("2026-01-01 00:00:05").unwrap()).unwrap());
    let awake = app.m.bus.per.i2c.sensor.awake;
    app.run(13.0);
    let printed = app.m.serial();
    println!("{printed}");
    assert!(printed.contains(&format!("before it was woken: {awake}")), "{printed}");
    assert!(printed.contains("done"), "{printed}");
    assert!(!printed.contains("NO "), "{printed}");
    assert_eq!(app.output_writes(), []);
    assert!(app.sound.iter().all(|s| *s == 0));
}

/// Without the stock firmware before it, an app finds the sensor asleep, and the time of day not started.
#[test]
fn check_on_a_chip_just_switched_on() {
    let mut app = App::muted("check");
    app.run(9.0);
    let printed = app.m.serial();
    assert!(printed.contains("before it was woken: false"), "{printed}");
    assert!(printed.contains("ok sensor [01, 08, 48]"), "{printed}");
    assert!(printed.contains("NO RTC 00:00:00, on false"), "{printed}");
}

/// No co-processor answers in the emulator. The app goes on, and so do the interrupts and the clock.
#[test]
fn the_float_unit_is_undefined() {
    for mut app in [App::muted("float_unit"), App::after_stock_firmware("float_unit", true)] {
        app.m.undefined_handled = true;
        app.run(5.0);
        let printed = app.m.serial().replace('\r', "");
        assert!(
            printed.contains("VFP identity:\n  undefined\nFPA status:\n  undefined"),
            "{printed}"
        );
        assert!(
            printed.matches("done").count() >= 2 && !printed.contains("panicked"),
            "{printed}"
        );
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("float-unit.ppm"), app.m.bus.screen.ppm()).unwrap();
        assert!(app.sound.iter().all(|s| *s == 0));
    }
}
