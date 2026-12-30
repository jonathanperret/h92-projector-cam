//! The app `display`, which projects pictures from the computer, with the emulator's computer at the other end. What the
//! controller itself does with such transfers, only the camera can tell.
use h92_app_tests::{Camera, SECOND, built, elf, noise, stock_firmware};
use h92emu::cardimage;
use h92emu::computer::{Device, Speed, Transfer};
use h92emu::image::patch_usb_unlock;
use h92emu::periph::sdc::Card;
use std::io::Read;
use std::os::unix::net::UnixListener;
use std::process::Command;

const APP: (u16, u16) = (0x1209, 0x0001);
const DISK: (u16, u16) = (0x1b3f, 0x8301);
const LENGTH: usize = 153_600;
/// Where the pictures go, as the descriptors say
const LINK: u8 = 0;
const PICTURES: u8 = 1;

fn gone(c: &mut Camera, seconds: f64) -> bool {
    c.m.usb_until(seconds, |m| m.bus.per.usb.host.device.is_none()).unwrap()
}
/// The app in the place of the stock firmware's disk
fn started(app: &[u8], full_speed: bool) -> (Camera, Device) {
    let mut m = stock_firmware();
    patch_usb_unlock(&mut m.bus.per.flash.data).unwrap();
    m.bus.per.sdc.card = Some(Card::new(cardimage::with_files(&[]).unwrap()));
    m.bus.per.usb.host.full_speed = full_speed;
    m.power_key(true);
    let mut c = Camera { m };
    c.run(SECOND * 3 / 2);
    c.m.power_key(false);
    c.run(SECOND * 4);
    c.m.plug_in_computer();
    assert_eq!(c.m.enumerated(4.0).unwrap().id(), DISK);
    c.run(SECOND);
    c.m.take_over(app).unwrap();
    assert!(gone(&mut c, 2.0));
    // The link of every app may come first, with one interface
    loop {
        let d = c.m.enumerated(3.0).unwrap();
        assert_eq!(d.id(), APP);
        if d.configuration[4] == 2 {
            return (c, d);
        }
        assert!(gone(&mut c, 2.0));
    }
}
fn begin(c: &mut Camera) {
    c.m.control_out([0x41, 1, 0, 0, PICTURES, 0], &[]).unwrap();
}
fn send(c: &mut Camera, picture: &[u8]) {
    assert_eq!(picture.len(), LENGTH);
    c.m.usb_out(2, picture, 1.0).unwrap();
}
/// What a picture looks like, red, green and blue from the top left corner
fn seen(picture: &[u8]) -> Vec<u8> {
    let mut rgb = vec![];
    for y in 0..240 {
        for x in 0..320 {
            let at = 2 * (x * 240 + 239 - y);
            let p = u16::from_le_bytes([picture[at], picture[at + 1]]) as u32;
            let wide = |v: u32, bits: u32| (v * 255 / ((1 << bits) - 1)) as u8;
            rgb.extend([wide(p >> 11, 5), wide(p >> 5 & 63, 6), wide(p & 31, 5)]);
        }
    }
    rgb
}
fn projection(c: &Camera) -> Option<Vec<u8>> {
    c.m.bus.projection().map(|s| s.rgb().to_vec())
}
fn shows(c: &Camera, picture: &[u8]) -> bool {
    projection(c).is_some_and(|p| p == seen(picture))
}
fn back_to_the_disk(c: &mut Camera) {
    assert_eq!(c.m.enumerated(10.0).unwrap().id(), DISK);
    assert!(projection(c).is_none(), "the lamp is on");
}

#[test]
fn pictures_at_both_speeds() {
    for hub in [false, true] {
        let (mut c, d) = started(&elf("display"), hub);
        assert_eq!(d.speed, if hub { Speed::Full } else { Speed::High });
        // The class of the interface, then its endpoint: 512 or 64 bytes
        let largest = if hub { [64, 0] } else { [0, 2] };
        let of_pictures = [
            &[9, 4, PICTURES, 0, 1, 0xFF, 0x93, 1, 0, 7, 5, 2, 2][..],
            &largest,
            &[0],
        ]
        .concat();
        assert!(d.configuration.ends_with(&of_pictures), "{:x?}", d.configuration);
        c.run(SECOND);
        assert!(projection(&c).is_none(), "the lamp waits for a picture");
        begin(&mut c);
        for i in 0..4 {
            let p = noise(LENGTH, i);
            send(&mut c, &p);
            c.run(SECOND / 20);
            assert!(shows(&c, &p), "picture {i}");
        }
        // The link is beside it
        assert_eq!(
            c.m.control_in([0xC1, 0, 0, 0, LINK, 0, 64, 0]).unwrap(),
            b"H92\x01\x00\x10"
        );
        // Refused: what nobody knows
        assert!(c.m.control_out([0x41, 9, 0, 0, PICTURES, 0], &[]).is_err());
    }
}

/// Pictures come without a pause: the newest is shown, and each starts with the projector's refresh.
#[test]
fn as_fast_as_they_come() {
    let (mut c, _) = started(&elf("display"), false);
    begin(&mut c);
    let one_colour = |i: u8| vec![i.wrapping_mul(37); LENGTH];
    let mut colours = vec![];
    let start = c.m.cpu.steps;
    let mut before = c.m.bus.screen.rgb().to_vec();
    for i in 0..200 {
        let id = c.m.bus.per.usb.host.submit(2, Transfer::Out(one_colour(i), false));
        while !c.m.bus.per.usb.host.done(id) {
            c.m.run(SECOND / 5000, &[], |_| {});
            let now = c.m.bus.screen.rgb();
            if now != before {
                assert!(c.m.bus.per.display.refreshes()[1], "not with the projector's refresh");
                assert!(now.chunks(3).all(|p| p == &now[..3]), "parts of two pictures");
                before = now.to_vec();
                // Which of the last ones it is
                colours.push(
                    (0..=i)
                        .rev()
                        .find(|n| seen(&one_colour(*n))[..3] == now[..3])
                        .map(|n| i - n),
                );
            }
        }
        c.m.bus.per.usb.host.outcome(id).unwrap().unwrap();
    }
    let seconds = (c.m.cpu.steps - start) as f64 / SECOND as f64;
    println!(
        "{} of 200 shown in {seconds:.2} s, behind by {colours:?}",
        colours.len()
    );
    // The emulated projector refreshes 45.1 times a second
    assert!(
        colours.len() as f64 > 44.0 * seconds,
        "{} in {seconds} s",
        colours.len()
    );
    // But for the first, which the app's own message holds up: one waits for the refresh for the 6 ms that sending leaves, in which two more can come
    assert!(colours[1..].iter().all(|n| n.is_some_and(|n| n <= 3)), "{colours:?}");
    c.run(SECOND / 20);
    assert!(shows(&c, &one_colour(199)));
}

/// The program on the computer was ended in the middle of a picture. The next one starts anew.
#[test]
fn part_of_a_picture() {
    let (mut c, _) = started(&elf("display"), false);
    let p = |i| noise(LENGTH, i);
    // Before the first request a packet or two may be taken: nothing of them is seen
    let _ = c.m.usb_out(2, &p(7)[..1024], 0.1);
    for i in 0..3 {
        begin(&mut c);
        send(&mut c, &p(i));
        c.m.usb_out(2, &p(9)[..512 * (100 + i as usize)], 1.0).unwrap();
        c.run(SECOND / 20);
        assert!(shows(&c, &p(i)));
    }
    // The cable
    c.m.bus.per.usb.computer = false;
    c.run(3 * SECOND);
    assert!(projection(&c).is_none(), "the lamp is still on");
    c.m.bus.per.usb.computer = true;
    assert_eq!(c.m.enumerated(3.0).unwrap().id(), APP);
    begin(&mut c);
    send(&mut c, &p(4));
    c.run(SECOND / 20);
    assert!(shows(&c, &p(4)));
}

#[test]
fn ways_out() {
    // The computer is silent
    let (mut c, _) = started(&elf("display"), false);
    begin(&mut c);
    send(&mut c, &noise(LENGTH, 1));
    c.run(SECOND);
    assert!(projection(&c).is_some());
    c.run(3 * SECOND / 2);
    assert!(projection(&c).is_none(), "the lamp is still on");
    let said = c.m.control_in([0xC1, 1, 0, 0, LINK, 0, 0, 16]).unwrap();
    assert_eq!(said, b"1 pictures shown of 1, in 0 ms\r\n");
    assert!(!gone(&mut c, 55.0), "too early");
    assert!(gone(&mut c, 10.0));
    back_to_the_disk(&mut c);

    // It asks, while pictures come
    let (mut c, _) = started(&elf("display"), false);
    begin(&mut c);
    send(&mut c, &noise(LENGTH, 1));
    c.m.control_out([0x41, 3, 1, 0, LINK, 0], &[]).unwrap();
    assert!(gone(&mut c, 1.0));
    back_to_the_disk(&mut c);

    // The power key
    let (mut c, _) = started(&elf("display"), false);
    begin(&mut c);
    send(&mut c, &noise(LENGTH, 1));
    c.m.power_key(true);
    c.run(SECOND / 5);
    c.m.power_key(false);
    assert!(gone(&mut c, 1.0));
    back_to_the_disk(&mut c);

    // A panic, though pictures go on coming
    let app = std::fs::read(built("test-apps", "--bin", "pictures_panic")).unwrap();
    let (mut c, _) = started(&app, false);
    begin(&mut c);
    for i in 0..70 {
        if c.m.usb_out(2, &noise(LENGTH, i), 1.0).is_err() {
            break;
        }
        c.run(SECOND / 2);
        assert!(projection(&c).is_none(), "the lamp is on after a panic");
        c.run(SECOND / 2);
    }
    assert!(gone(&mut c, 5.0));
    back_to_the_disk(&mut c);
}

/// The program for macOS itself, `display/`, built before: its display is projected, for a look at the file. It needs the
/// permission to record the screen.
#[test]
#[ignore = "macOS only, and the display appears on this computer"]
fn the_mac_program() {
    let path = std::env::temp_dir().join(format!("h92-display-{}", std::process::id()));
    let listener = UnixListener::bind(&path).unwrap();
    let program = concat!(env!("CARGO_MANIFEST_DIR"), "/../../display/.build/release/display");
    let mut program = Command::new(program).env("H92_DISPLAY", &path).spawn().unwrap();
    let mut socket = listener.accept().unwrap().0;
    let (mut c, _) = started(&elf("display"), false);
    begin(&mut c);
    let mut picture = vec![0; LENGTH];
    // The first ones were taken before the desktop was complete
    for _ in 0..40 {
        socket.read_exact(&mut picture).unwrap();
        send(&mut c, &picture);
    }
    c.run(SECOND / 20);
    program.kill().unwrap();
    program.wait().unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(shows(&c, &picture));
    let file = std::env::temp_dir().join("h92-projection.ppm");
    std::fs::write(&file, [b"P6 320 240 255\n", &projection(&c).unwrap()[..]].concat()).unwrap();
    println!("the projection: {}", file.display());
}
