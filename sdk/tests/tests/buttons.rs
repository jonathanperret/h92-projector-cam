//! Two buttons at once, as an app in Rust and one in C see them; and Power with the projector's button, which switch
//! the projector.
use h92_app_tests::{App, Camera, SECOND, built, empty_card, fill, game};

const PROJECTOR: u32 = 2;
const RIGHT: u32 = 8;
const LEFT: u32 = 7;
const OK: u32 = 1;
const SHUTTER: u32 = 12;

/// Pairs held one after the other, either button first down and first up, and the power button with a pair.
fn play(app: &mut App) -> Vec<String> {
    app.run(0.5);
    let before = app.m.serial().len();
    for [a, b] in [
        [RIGHT, OK],
        [LEFT, RIGHT],
        [LEFT, PROJECTOR],
        [SHUTTER, PROJECTOR],
        [SHUTTER, LEFT],
        [SHUTTER, OK],
    ] {
        for up_last in [a, b] {
            app.m.hold(Some(a));
            app.run(0.1);
            app.m.hold_two([a, b]);
            app.run(0.1);
            app.m.hold(Some(up_last));
            app.run(0.1);
            app.m.hold(None);
            app.run(0.1);
        }
    }
    app.m.hold_two([LEFT, OK]);
    app.run(0.1);
    app.m.power_button(true);
    app.run(0.2);
    let said = app.m.serial()[before..].to_string();
    said.lines().map(|l| l.trim().to_string()).collect()
}
/// The same with other words: `+` for a button that goes down, `-` for one that goes up.
const WANTED: &str = "+Right +Ok -Ok -Right +Right +Ok -Right -Ok \
    +Left +Right -Right -Left +Left +Right -Left -Right \
    +Left +Projector -Projector -Left +Left +Projector -Left -Projector \
    +Shutter +Projector -Projector -Shutter +Shutter +Projector -Shutter -Projector \
    +Shutter +Left -Left -Shutter +Shutter +Left -Shutter -Left \
    +Shutter +Ok -Ok -Shutter +Shutter +Ok -Shutter -Ok \
    +Left +Ok +Power";

#[test]
fn in_rust() {
    let said = play(&mut App::cold("hello"));
    let short = |l: &String| {
        let (what, button) = l.split_once('(').unwrap();
        let button = button.split([',', ')']).next().unwrap();
        format!("{}{button}", if what == "Pressed" { '+' } else { '-' })
    };
    assert_eq!(said.iter().map(short).collect::<Vec<_>>().join(" "), WANTED);
}

#[test]
fn in_c() {
    let said = play(&mut App::in_c("examples/hello.c"));
    let short = |l: &String| {
        let (button, what) = l.split_once(' ').unwrap();
        format!("{}{button}", if what == "pressed" { '+' } else { '-' })
    };
    let said = said.iter().map(short).collect::<Vec<_>>().join(" ");
    assert_eq!(said.to_lowercase(), WANTED.to_lowercase());
}

/// Holds the projector's button, or not, and the power button, or not, for a time.
fn hold(app: &mut App, projector: bool, power: bool, seconds: f64) {
    app.m.hold(projector.then_some(PROJECTOR));
    app.m.power_button(power);
    app.run(seconds);
}
fn lit(app: &App) -> bool {
    app.m.bus.projection().is_some()
}

/// `hello` in Rust and in C, which switch the projector by its button alone too, and end when the power button is let
/// go.
#[test]
fn power_and_projector() {
    for mut app in [App::cold("hello"), App::in_c("examples/hello.c")] {
        app.run(0.5);
        let mut on = false;
        for (first, last) in [(true, true), (true, false), (false, true), (false, false)] {
            hold(&mut app, first, !first, 0.05);
            hold(&mut app, true, true, 0.3);
            on = !on;
            assert_eq!(lit(&app), on, "projector's button first {first}, last {last}");
            hold(&mut app, last, !last, 0.2);
            hold(&mut app, false, false, 0.2);
            assert_eq!(lit(&app), on);
        }
        assert!(!app.m.serial().contains("Power"), "{}", app.m.serial());
        // The projector shows the picture
        hold(&mut app, true, true, 0.2);
        hold(&mut app, false, false, 0.2);
        assert_eq!(app.m.bus.projection().unwrap().rgb(), app.m.bus.screen.rgb());
        // Too far apart: each for itself
        hold(&mut app, true, false, 0.3);
        assert!(!lit(&app), "the example's own button");
        hold(&mut app, true, true, 0.1);
        assert!(!lit(&app) && app.m.serial().contains("Power"));
    }
}

#[test]
fn a_game_does_not_pause() {
    let mut app = App::of(&game("rocks"));
    app.run(1.0);
    app.press(OK, 1.0);
    hold(&mut app, false, true, 0.05);
    hold(&mut app, true, true, 0.2);
    hold(&mut app, false, false, 0.2);
    let shown = app.m.bus.projection().expect("the projector is off").rgb();
    assert_eq!(shown, app.m.bus.screen.rgb());
    // It goes on by itself; the pause, by a short press of the power button alone, does not
    app.run(0.2);
    assert_ne!(shown, app.m.bus.screen.rgb());
    hold(&mut app, false, true, 0.06);
    hold(&mut app, false, false, 0.3);
    let paused = app.m.bus.screen.rgb();
    app.run(0.3);
    assert_eq!(paused, app.m.bus.screen.rgb());
}

/// From the launcher to an app and back the projector stays as it is; it is off when the camera restarts.
#[test]
fn the_projector_from_app_to_app() {
    let read = |path| std::fs::read(path).unwrap();
    let hello = read(built("h92", "--example", "hello"));
    let mut card = empty_card(40, fatfs::FatType::Fat32);
    fill(&mut card, &[("APPS/HELLO.ELF", &hello)]);
    let mut c = Camera::with_app(Some(card), &read(built("launcher", "--bin", "launcher")));
    let lit = |c: &Camera| c.m.bus.projection().is_some();
    let both = |c: &mut Camera, seconds: u64| {
        c.m.hold(Some(PROJECTOR));
        c.m.power_button(true);
        c.run(SECOND / 10 * seconds);
        c.m.hold(None);
        c.m.power_button(false);
        c.run(SECOND / 5);
    };
    let back = "launcher: 1 apps in APPS, 0 is selected\n";
    c.until_said(8 * SECOND, back);
    c.run(SECOND / 5);
    both(&mut c, 2);
    assert!(lit(&c));
    c.m.bus.per.uart.out.clear();
    c.m.hold(Some(OK));
    c.run(SECOND / 10);
    c.m.hold(None);
    c.until_said(8 * SECOND, "hello from Rust");
    c.run(SECOND / 2);
    assert!(lit(&c), "off in the app");
    // Off, and on again; the app ends after 3 s with both buttons held
    both(&mut c, 2);
    assert!(!lit(&c));
    both(&mut c, 32);
    c.until_said(8 * SECOND, back);
    assert!(lit(&c), "off in the launcher");
    // The launcher ends, and with it the program
    c.m.power_button(true);
    c.run(SECOND / 5);
    c.m.power_button(false);
    assert_eq!(c.m.run(5 * SECOND, &[], |_| {}), h92emu::machine::Stop::Reset);
    assert!(!lit(&c), "on after the end");
}
