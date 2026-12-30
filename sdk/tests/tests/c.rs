//! Apps in C.
use sdk_tests::{c_app, run, start_app};

#[test]
fn the_c_library_works() {
    let mut m = start_app(&c_app("tests/selftest.c"));
    run(&mut m, 3.0);
    assert!(m.serial().contains("all is well"), "{}", m.serial());
    // The last thing it does, on purpose
    assert!(m.serial().contains("was freed before"), "{}", m.serial());
    let [red, green, _] = m.bus.screen.pixel(300, 200);
    assert!(red > 100 && green == 0, "the message is not on the screen");
}

#[test]
fn hello_shows_keys_and_ends() {
    let mut m = start_app(&c_app("examples/hello.c"));
    run(&mut m, 0.5);
    assert_eq!(m.bus.screen.pixel(50, 190), [255, 0, 0]);
    m.hold(Some(7));
    run(&mut m, 0.2);
    m.hold(None);
    run(&mut m, 0.2);
    assert!(m.serial().contains("Left pressed\r\nLeft held for "), "{}", m.serial());
}
