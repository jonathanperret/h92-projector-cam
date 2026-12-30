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
