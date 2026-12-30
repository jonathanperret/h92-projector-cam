//! The example `clock`, with a date given to the emulator's battery-kept counter.
use h92_app_tests::App;
use h92emu::periph::rtc::{counter_seconds, parse_date};

const OK: u32 = 1;
const LEFT: u32 = 7;
const RIGHT: u32 = 8;

fn seconds(date: &str) -> u64 {
    counter_seconds(parse_date(date).unwrap()).unwrap()
}
fn at(mut app: App, date: &str) -> App {
    app.m.bus.per.pmu.set_seconds(seconds(date));
    app
}

#[test]
fn shows_the_date_and_rings() {
    let mut app = at(App::cold("clock"), "2027-12-31 23:59:58");
    app.run(3.0);
    let printed = app.m.serial();
    assert!(printed.contains("Fri 2027-12-31 23:59:59"), "{printed}");
    assert!(printed.contains("Sat 2028-01-01 00:00:00"), "{printed}");
    app.press(OK, 2.0);
    assert!(!app.m.serial().contains("alarm"));
    app.run(2.0);
    let printed = app.m.serial();
    assert_eq!(printed.matches("alarm").count(), 1, "{printed}");
}

#[test]
fn sets_the_clock() {
    let mut app = at(App::cold("clock"), "2027-02-28 23:30:00");
    app.run(1.0);
    app.press(RIGHT, 1.5);
    let printed = app.m.serial();
    // Both clocks
    assert!(
        printed.contains("Mon 2027-03-01 00:30:02, time of day 00:30:02"),
        "{printed}"
    );
    assert!((3600..3604).contains(&(app.m.bus.per.pmu.seconds() - seconds("2027-02-28 23:30:00"))));
    app.press(LEFT, 1.5);
    assert!(app.m.serial().contains("Sun 2027-02-28 23:30:0"));
}

/// The time of day that the stock firmware has started goes on, and the flash is not written.
#[test]
fn agrees_with_the_stock_firmware() {
    let mut app = App::after_stock_firmware("clock", true);
    app.run(1.5);
    let printed = app.m.serial();
    let line = printed.lines().rfind(|l| l.contains(", time of day")).expect(&printed);
    let (date, time) = line.split_once(", time of day ").unwrap();
    assert!(date.contains("2026-01-01") && date.ends_with(time), "{line}");
}
