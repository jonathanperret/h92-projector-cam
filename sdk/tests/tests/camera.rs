//! Apps that work on pictures.
use h92_app_tests::{close, App};

/// Checks some pixels of the screen, each with its colour, within a tolerance.
fn check(app: &App, pixels: &[(i32, i32, [u8; 3])], by: u8) {
    for &(x, y, colour) in pixels {
        let p = app.m.bus.screen.pixel(x as _, y as _);
        assert!(close(p, colour, by), "({x}, {y}) is {p:?}, not {colour:?}");
    }
}

#[test]
fn a_picture_in_rows_is_turned_for_the_screen() {
    let mut app = App::cold("rows");
    app.run(2.0);
    let m = &app.m;
    assert!(m.serial().contains("same picture: true"), "{}", m.serial());
    assert_eq!(m.bus.refused, None);
    for (x, y, colour) in [
        (2, 2, [255; 3]),
        (318, 238, [0, 0, 255]),
        (318, 2, [255, 0, 0]),
        (2, 238, [0, 255, 0]),
        (160, 120, [131, 130, 0]),
    ] {
        let p = m.bus.screen.pixel(x, y);
        assert!(close(p, colour, 8), "({x}, {y}) is {p:?}, not {colour:?}");
    }
}

/// A file of another program, larger and smaller; and one made here, read again.
#[test]
fn jpeg_files() {
    let mut app = App::cold("jpeg");
    app.run(4.0);
    let said = app.m.serial();
    assert!(said.contains("(250, 187) read"), "{said}");
    assert!(said.contains("done"), "{said}");
    assert_eq!(app.m.bus.refused, None);
    let (red, green, blue, white) = ([255, 0, 0], [0, 255, 0], [0, 0, 255], [255; 3]);
    // The file in the left half, 160 x 119 from line 60 on, and the one made here in the right half
    let corners = |x: i32| {
        [
            (x + 10, 70, red),
            (x + 150, 70, green),
            (x + 10, 170, blue),
            (x + 150, 170, white),
        ]
    };
    check(&app, &corners(0), 24);
    check(&app, &corners(160), 24);
    check(
        &app,
        &[(80, 65, [127, 11, 128]), (240, 120, [255, 255, 0]), (80, 30, [0; 3])],
        24,
    );
}

const RIGHT: u32 = 8;
const LEFT: u32 = 7;
const OK: u32 = 1;

/// The scene of the emulator, in an area of the screen.
fn check_scene(app: &App, (left, top): (i32, i32), (width, height): (i32, i32)) {
    let scene = [
        (60, 90, [255, 255, 0]),
        (100, 90, [0, 255, 255]),
        (140, 90, [0, 255, 0]),
        (180, 90, [255, 0, 255]),
        (220, 90, [255, 0, 0]),
        (260, 90, [0, 0, 255]),
        (160, 135, [40, 70, 110]),
        (160, 195, [128, 128, 128]),
    ]
    .map(|(x, y, c)| (left + x * width / 320, top + y * height / 240, c));
    check(app, &scene, 24);
}
fn press(app: &mut App, key: u32) {
    app.press(key, 0.5);
}

/// On a chip just switched on, and after the stock firmware, which has the sensor on.
#[test]
fn live_pictures() {
    for mut app in [App::cold("viewfinder"), App::after_stock_firmware("viewfinder", false)] {
        app.run(2.5);
        check_scene(&app, (0, 0), (320, 240));
        let said = app.m.serial();
        // The emulator's sensor gives 30 pictures a second
        assert!(
            said.contains("30 pictures in 10") || said.contains("31 pictures in 10"),
            "{said}"
        );
        // The whole of the sensor's picture, 16 to 9, between black bars
        press(&mut app, RIGHT);
        app.run(1.0);
        assert!(app.m.serial().contains("started: Whole"), "{}", app.m.serial());
        check_scene(&app, (0, 30), (320, 180));
        check(&app, &[(100, 10, [0; 3]), (100, 230, [0; 3])], 0);
        // By hand: a quarter of the longest exposure, without gain. The registers hold them until 0x1F has bit 7
        press(&mut app, LEFT);
        app.run(1.0);
        assert!(app.m.serial().contains("lines: 188, gain: 16"), "{}", app.m.serial());
        assert_eq!(app.m.bus.refused, None);
    }
}

#[test]
fn a_photo() {
    let mut app = App::cold("photo");
    app.run(1.0);
    app.press(OK, 1.2);
    let said = app.m.serial();
    assert!(said.contains("photo: "), "{said}");
    check(&app, &[(20, 120, [0; 3]), (300, 120, [0; 3])], 0);
    check_scene(&app, (40, 30), (240, 180));
    // The live pictures go on after it
    app.run(3.0);
    check_scene(&app, (0, 0), (320, 240));
    assert!(!app.m.serial().contains("error"), "{}", app.m.serial());
}
