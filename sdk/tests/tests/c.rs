//! Apps in C.
use h92_app_tests::App;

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
