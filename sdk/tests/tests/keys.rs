//! Two keys at once, as an app in Rust and one in C see them.
use h92_app_tests::App;

const PROJECTOR: u32 = 2;
const RIGHT: u32 = 8;
const LEFT: u32 = 7;
const OK: u32 = 1;

/// Pairs held one after the other, either key first down and first up, and the power key with a pair.
fn play(app: &mut App) -> Vec<String> {
    app.run(0.5);
    let before = app.m.serial().len();
    for [a, b] in [[RIGHT, OK], [LEFT, RIGHT], [LEFT, PROJECTOR]] {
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
    app.m.power_key(true);
    app.run(0.1);
    let said = app.m.serial()[before..].to_string();
    said.lines().map(|l| l.trim().to_string()).collect()
}
/// The same with other words: `+` for a key that goes down, `-` for one that goes up.
const WANTED: &str = "+Right +Ok -Ok -Right +Right +Ok -Right -Ok \
    +Left +Right -Right -Left +Left +Right -Left -Right \
    +Left +Projector -Projector -Left +Left +Projector -Left -Projector \
    +Left +Ok +Power";

#[test]
fn in_rust() {
    let said = play(&mut App::cold("hello"));
    let short = |l: &String| {
        let (what, key) = l.split_once('(').unwrap();
        let key = key.split([',', ')']).next().unwrap();
        format!("{}{key}", if what == "Pressed" { '+' } else { '-' })
    };
    assert_eq!(said.iter().map(short).collect::<Vec<_>>().join(" "), WANTED);
}

#[test]
fn in_c() {
    let said = play(&mut App::in_c("examples/hello.c"));
    let short = |l: &String| {
        let (key, what) = l.split_once(' ').unwrap();
        format!("{}{key}", if what == "pressed" { '+' } else { '-' })
    };
    let said = said.iter().map(short).collect::<Vec<_>>().join(" ");
    assert_eq!(said.to_lowercase(), WANTED.to_lowercase());
}
