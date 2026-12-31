//! The app `display`, which projects pictures from the computer, with the emulator's computer at the other end. What the
//! controller itself does with such transfers, only the camera can tell. The logic has its tests in `h92/src/usb/pictures.rs`.
#[path = "common/link.rs"]
mod link;
mod pyusb;
use h92_app_tests::{Camera, SECOND, built, elf, noise, symbol};
use std::io::Read;
use std::os::unix::net::UnixListener;
use std::process::Command;

const LENGTH: usize = 153_600;
/// Where the pictures go, as the descriptors say
const PICTURES: u8 = 0;
const LINK: u8 = 1;

/// A camera with this program alone, whose flash is empty, and a cable to a computer
fn alone(program: &[u8]) -> Camera {
    let mut m = h92_app_tests::alone(program);
    m.bus.per.uart.echo = false;
    m.plug_in_computer();
    let mut c = Camera { m };
    c.m.enumerated(3.0).unwrap();
    c
}
/// The next device, by its name and the number of its interfaces, after the one that is there has gone
fn next(c: &mut Camera, seconds: f64) -> (String, u8) {
    assert!(gone(c, seconds), "it stays");
    let d = c.m.enumerated(5.0).unwrap();
    (d.strings[1].clone().unwrap(), d.configuration[4])
}
fn gone(c: &mut Camera, seconds: f64) -> bool {
    c.m.usb_until(seconds, |m| m.bus.per.usb.host.device.is_none()).unwrap()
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

/// Pictures arrive, each pixel in its place and colour, and light the lamp. Then the computer asks the app to leave: without a home,
/// it is for the loader.
#[test]
fn pictures_and_away() {
    let c = &mut alone(&elf("display"));
    assert!(projection(c).is_none(), "the lamp waits for a picture");
    begin(c);
    for i in 0..3 {
        let p = noise(LENGTH, i);
        send(c, &p);
        c.run(SECOND / 20);
        assert!(shows(c, &p), "picture {i}");
    }
    c.m.control_out([0x41, 3, 1, 0, LINK, 0], &[]).unwrap();
    assert_eq!(next(c, 1.0).0, "H92 loader");
    assert!(projection(c).is_none(), "the lamp is on");
}

/// The data of requests of all sizes, at the pace of the computer, come through whole
#[test]
fn long_requests() {
    let c = &mut alone(&elf("display"));
    let mut wrong = vec![];
    for (i, n) in [1, 64, 96, 128, 129, 130, 256, 960, 1920, 4096].into_iter().enumerate() {
        let d = noise(n, i as u32);
        let done = c.m.control_out([0x41, 4, 0, 0, PICTURES, 0], &d);
        let n = n.to_le_bytes();
        if done.is_err() || c.m.control_in([0xC1, 4, 0, 1, PICTURES, 0, n[0], n[1]]).as_ref() != Ok(&d) {
            wrong.push(d.len());
        }
    }
    assert_eq!(wrong, [] as [usize; 0]);
}

/// TRIAL: the tool goes through the ways to receive
#[test]
#[ignore = "for the trial on the camera, longer than the others"]
fn the_ways_to_receive() {
    pyusb::tool(&mut alone(&elf("display")), "usb_check.py", &[]);
}
/// TRIAL: a way that is not heard of for 1 s ends
#[test]
fn back_to_the_first_way() {
    let c = &mut alone(&elf("display"));
    c.m.control_out([0x41, 5, 5, 0, PICTURES, 0], &[]).unwrap();
    let state = |c: &mut Camera| c.m.control_in([0xC1, 5, 0, 0, PICTURES, 0, 16, 0]).unwrap();
    assert_eq!(state(c)[0], 5);
    c.m.usb_until(1.2, |_| false).unwrap();
    let s = state(c);
    assert_eq!((s[0], s[12]), (0, 1));
}

/// A tone from the computer, in requests of 20 ms, comes out of the loudspeaker beside the pictures, without a gap
#[test]
fn sound() {
    let c = &mut alone(&elf("display"));
    begin(c);
    let tone = |i: usize| (8000.0 * (i as f64 * 1000.0 * std::f64::consts::TAU / 48000.0).sin()) as i16;
    let mut out = vec![];
    for part in 0..25 {
        let d: Vec<u8> = (960 * part..960 * (part + 1))
            .flat_map(|i| tone(i).to_le_bytes())
            .collect();
        let start = c.m.cpu.steps;
        c.m.control_out([0x41, 3, 0, 0, PICTURES, 0], &d).unwrap();
        if part % 5 == 0 {
            send(c, &noise(LENGTH, part as u32));
        }
        let left = (SECOND / 50).saturating_sub(c.m.cpu.steps - start);
        c.run(left);
        out.extend(c.m.take_sound());
    }
    let heard = h92_app_tests::heard(&out);
    println!("{} samples, {} heard", out.len(), heard.len());
    let middle = &heard[2400..heard.len() - 2400];
    assert!(middle.len() > 9600);
    assert!((h92_app_tests::frequency(middle, 48000.0) - 1000.0).abs() < 10.0);
    // Everywhere as loud: no gap
    let level = |d: &[i16]| h92_app_tests::amplitude(d, 1000.0, 48000.0);
    let whole = level(&middle[..480]);
    for d in middle.as_chunks::<480>().0 {
        assert!((level(d) / whole - 1.0).abs() < 0.1);
    }
}

/// From our firmware by `run_app.py`, and back to it by the limit of an app that gets nothing, with its copy untouched
#[test]
fn from_our_firmware_and_back() {
    let c = &mut alone(&std::fs::read(built("firmware", "--bin", "firmware")).unwrap());
    let app = elf("display");
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../target/armv4t-none-eabi/release/examples/display"
    );
    let (good, text) = link::tool_until(c, &["run_app.py", path], |_, _| false);
    assert!(good && text.contains("CRC right"), "{text}");
    assert_eq!(next(c, 2.0).1, 2);
    c.m.bus.poke32(symbol(&app, "H92_LEAVE_AFTER"), 500);
    begin(c);
    send(c, &noise(LENGTH, 1));
    c.run(SECOND / 20);
    assert!(shows(c, &noise(LENGTH, 1)));
    assert_eq!(next(c, 1.0), ("H92 projector camera".into(), 1));
    assert!(projection(c).is_none(), "the lamp is on");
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
    let c = &mut alone(&elf("display"));
    begin(c);
    let mut picture = vec![0; LENGTH];
    // The first ones were taken before the desktop was complete
    for _ in 0..40 {
        socket.read_exact(&mut picture).unwrap();
        send(c, &picture);
    }
    c.run(SECOND / 20);
    program.kill().unwrap();
    program.wait().unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(shows(c, &picture));
    let file = std::env::temp_dir().join("h92-projection.ppm");
    std::fs::write(&file, [b"P6 320 240 255\n", &projection(c).unwrap()[..]].concat()).unwrap();
    println!("the projection: {}", file.display());
}
