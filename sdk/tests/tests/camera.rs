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

/// The check for the camera itself. The emulator's sensor is faster than the real one, does not follow its settings,
/// and shows the same scene in both sizes: those lines say NO here, and no other.
#[test]
fn check_pictures_finds_what_the_emulator_has() {
    for (mut app, muted) in [
        (App::cold("check_pictures"), false),
        (App::after_stock_firmware("check_pictures", true), true),
    ] {
        app.run(22.0);
        let printed = app.m.serial();
        println!("{printed}");
        assert!(printed.contains("done"), "{printed}");
        let wrong: Vec<&str> = printed.lines().filter(|l| l.starts_with("NO ")).collect();
        let expected = ["pictures/s", "1280 x 720", "2 x lines", "2 x gain", "2 x red"];
        assert_eq!(wrong.len(), expected.len(), "{wrong:?}");
        for (line, part) in wrong.iter().zip(expected) {
            assert!(line.contains(part), "{line}");
        }
        assert!(
            printed.lines().all(|l| l.len() <= 40),
            "too long for the screen: {printed}"
        );
        assert_eq!(app.output_writes(), [], "muted {muted}");
        assert!(app.sound.is_empty());
        assert_eq!(app.m.bus.refused, None);
    }
}

/// Pairs of a register and a value that the sensor was sent, in order.
fn sent(app: &App) -> Vec<(u32, u32)> {
    const DATA: u32 = 0xC00B_000C;
    const QUEUE: u32 = 0xC00B_0024;
    let writes = app.m.bus.log.record.as_ref().unwrap().iter().filter(|a| a.write);
    let (bytes, queued): (Vec<_>, Vec<_>) = writes
        .filter(|a| [DATA, QUEUE].contains(&a.addr))
        .map(|a| (a.addr, a.value))
        .partition(|(a, _)| *a == DATA);
    let pairs = |b: &[(u32, u32)]| b.as_chunks::<2>().0.iter().map(|p| (p[0].1, p[1].1)).collect();
    if !queued.is_empty() {
        return pairs(&queued);
    }
    // One start and one stop for each pair, with the address before it
    bytes
        .as_chunks::<3>()
        .0
        .iter()
        .map(|b| {
            assert_eq!(b[0].1, 0x80);
            (b[1].1, b[2].1)
        })
        .collect()
}

/// The sensor is set as the stock firmware sets it: the same registers and values, in the same order.
#[test]
fn the_sensor_gets_what_the_stock_firmware_sends() {
    let stock = App::stock_firmware_from_the_start();
    let mut app = App::cold("viewfinder");
    app.m.bus.log.record = Some(vec![]);
    app.run(0.5);
    let (stock, ours) = (sent(&stock), sent(&app));
    let end = 1 + ours
        .iter()
        .position(|p| *p == (0x12, 0x04))
        .expect("the last of the table");
    assert!(end > 80);
    assert_eq!(stock[..end], ours[..end]);
    // Then the exposure, in registers that wait for the last of these
    let registers = |s: &[(u32, u32)]| s[end..end + 7].iter().map(|p| p.0).collect::<Vec<_>>();
    assert_eq!(registers(&ours), [0xC0, 0xC1, 0xC2, 0xC3, 0xC4, 0xC5, 0x1F]);
    assert_eq!(registers(&stock), registers(&ours));
}
