//! Writing the flash: only the emulator's copy of it. The app `flash-write-test` does the work.
use h92_app_tests::{Camera, SECOND, built, dump};
use h92emu::periph::flash::Flash;

const PLACE: usize = 0x7F_C000;
const SECTOR: usize = 0x1000;
const OK: u32 = 1;
const LEFT: u32 = 7;

fn app() -> Vec<u8> {
    std::fs::read(built("flash-write-test", "--bin", "flash-write-test")).unwrap()
}
fn press(c: &mut Camera, button: u32) {
    c.until_said(3 * SECOND, "any other button: leave");
    c.run(SECOND / 5);
    c.m.hold(Some(button));
    c.run(SECOND / 10);
    c.m.hold(None);
}
/// Runs the app with a flash that takes its time and that `change` prepares; what it says, and what the flash is like
/// then.
fn tried(start: fn(Option<Vec<u8>>, &[u8]) -> Camera, change: impl FnOnce(&mut Flash)) -> (String, Camera) {
    let mut c = start(None, &app());
    c.m.bus.per.flash.timed = true;
    let identity: Vec<u8> = (0..16 + 3 * 1024).map(|i| (i % 251) as u8).collect();
    c.m.bus.per.flash.set_identity(&identity).unwrap();
    change(&mut c.m.bus.per.flash);
    press(&mut c, OK);
    let said = c.until_said(12 * SECOND, "Press a button.");
    println!("{said}");
    (said, c)
}
/// Nothing but the sector may ever change, and no unknown command go out.
fn unharmed(c: &mut Camera, but: std::ops::Range<usize>) {
    let (now, before) = (&c.m.bus.per.flash, dump("flash.bin"));
    assert!(now.data[..but.start] == before[..but.start] && now.data[but.end..] == before[but.end..]);
    assert_eq!((now.unknown.as_slice(), now.too_early), (&[][..], 0));
}
fn time(said: &str, what: &str) -> u32 {
    let at = said.find(what).unwrap() + what.len();
    said[at..].split_whitespace().next().unwrap().parse().unwrap()
}

#[test]
fn edges_refusals_and_the_window_afterwards() {
    for start in [Camera::with_app, Camera::taken_over] {
        let mut commands = 0;
        let (said, mut c) = tried(start, |f| commands = f.erases);
        assert!(
            said.contains("All good.\nThe rest is unchanged") && !said.contains("BAD"),
            "{said}"
        );
        assert_eq!(said.matches(": good").count(), 16);
        // The usual times of the datasheet, and the reading back: the camera takes 6 ms for a sector, byte by byte
        assert!((16_000..24_000).contains(&time(&said, "\nerase: ")), "{said}");
        assert!((6_400..12_000).contains(&time(&said, "edges: ")), "{said}");
        unharmed(&mut c, 0..0);
        let f = &c.m.bus.per.flash;
        // At first, for `replace`, at the end; 4 pages across the edges, 2 for the ends, the copy, then the pages again
        assert_eq!((f.erases - commands, f.window_too_early), (3, 0));
        assert_eq!(f.programs, 4 + 2 + 1 + 6);
    }
}

#[test]
fn nothing_without_the_button() {
    let mut c = Camera::with_app(None, &app());
    press(&mut c, LEFT);
    c.until_said(SECOND, "Nothing was written.");
    unharmed(&mut c, 0..0);
    assert_eq!((c.m.bus.per.flash.erases, c.m.bus.per.flash.programs), (0, 0));
}

/// What the app says, and that it has sent nothing that changes the flash.
fn refused(change: impl FnOnce(&mut Flash)) -> String {
    let (said, c) = tried(Camera::with_app, change);
    assert_eq!((c.m.bus.per.flash.erases, c.m.bus.per.flash.programs), (0, 0));
    said
}
#[test]
fn a_sector_in_use_is_left_alone() {
    let said = refused(|f| f.data[PLACE + 77] = 0x7F);
    assert!(said.contains("The sector is in use."));
}
#[test]
fn another_chip_is_refused() {
    let said = refused(|f| f.id = [0xEF, 0x40, 0x17]);
    assert!(said.contains("Refused: an unknown flash chip, [ef, 40, 17]"));
}
#[test]
fn a_protected_chip_is_refused() {
    let said = refused(|f| f.protection = 0x1C);
    assert!(said.contains("Refused: the flash is protected"));
}

/// Neither endless waiting nor a word of success.
#[test]
fn a_chip_that_never_finishes() {
    let mut c = Camera::with_app(None, &app());
    c.m.bus.per.flash.timed = true;
    c.m.bus.per.flash.stuck = true;
    press(&mut c, OK);
    let said = c.until_said(12 * SECOND, "Press a button.");
    assert!(
        said.contains("does not answer in time") && said.contains("THE SECTOR IS NOT BLANK"),
        "{said}"
    );
    assert_eq!((c.m.bus.per.flash.erases, c.m.bus.per.flash.too_early), (1, 0));
}

/// A byte that cannot be programmed, in the second of the pages.
#[test]
fn a_fault_in_the_middle() {
    let (said, mut c) = tried(Camera::with_app, |f| f.broken = Some(PLACE + 0x123));
    assert!(
        said.contains("Failed: the flash does not keep its contents at"),
        "{said}"
    );
    assert!(
        said.contains("7fc123\nThe sector is blank.\nThe rest is unchanged"),
        "{said}"
    );
    assert_eq!(c.m.bus.per.flash.programs, 2);
    unharmed(&mut c, PLACE..PLACE + SECTOR);
}
