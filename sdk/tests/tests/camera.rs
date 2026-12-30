//! Apps that work on pictures.
use h92_app_tests::{alone, close, elf, run};

#[test]
fn a_picture_in_rows_is_turned_for_the_screen() {
    let mut m = alone(&elf("rows", false));
    run(&mut m, 2.0);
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
