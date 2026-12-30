//! The USB driver and the serial port, with the emulator's computer at the other end of the cable.
use h92emu::cardimage;
use h92emu::computer::{Device, Failure, Speed};
use sdk_tests::{build, Camera, SECOND};

const OURS: (u16, u16) = (0x1209, 0x0001);
const DISK: (u16, u16) = (0x1b3f, 0x8301);
/// Endpoints of the serial port
const IN: u8 = 0x81;
const OUT: u8 = 9;
/// Set-up packets without their length: line coding, control lines
const SET_LINE: [u8; 6] = [0x21, 0x20, 0, 0, 0, 0];
const fn lines(dtr: u8) -> [u8; 6] {
    [0x21, 0x22, dtr, 0, 0, 0]
}

fn app() -> Vec<u8> {
    std::fs::read(build("h92", "--example", "usb_serial")).unwrap()
}
fn line_coding(bauds: u32) -> Vec<u8> {
    let mut d = bauds.to_le_bytes().to_vec();
    d.extend([0, 0, 8]);
    d
}

/// The computer sees the device go, once and for long enough, then the next one
fn after_an_unplug(c: &mut Camera, seconds: f64) -> Device {
    let before = c.m.bus.per.usb.host.unplugged;
    assert!(
        c.m.usb_until(1.0, |m| m.bus.per.usb.host.device.is_none()).unwrap(),
        "no unplug"
    );
    let gone = c.m.cpu.steps;
    assert!(
        c.m.usb_until(3.0, |m| m.bus.per.usb.connected()).unwrap(),
        "no connection"
    );
    assert!(c.m.cpu.steps - gone > SECOND / 5);
    let d = c.m.enumerated(seconds).unwrap();
    // The stock firmware disconnects once more by itself
    let times = if d.id() == OURS { 1 } else { 2 };
    assert_eq!(c.m.bus.per.usb.host.unplugged, before + times);
    d
}

/// The stock firmware in its disk mode, then the app in its place
fn after_the_stock_firmware() -> (Camera, Device) {
    let card = cardimage::with_files(&[]).unwrap();
    let mut c = Camera::stock(Some(card), 330_000_000);
    c.m.plug_in_computer();
    assert_eq!(c.m.enumerated(4.0).unwrap().id(), DISK);
    c.run(SECOND);
    c.start(&app());
    let d = after_an_unplug(&mut c, 3.0);
    (c, d)
}

fn check(c: &mut Camera, d: &Device) {
    println!("{d:x?}");
    assert_eq!((d.id(), d.speed), (OURS, Speed::Full));
    assert_eq!(d.strings[1].as_deref(), Some("H92 projector camera"));
    let ends: Vec<_> = d.endpoints().iter().map(|e| (e.address, e.kind, e.largest)).collect();
    assert_eq!(ends, [(0x86, 3, 8), (IN, 2, 64), (OUT, 2, 64)]);

    // What was printed before the computer opened the port
    assert_eq!(c.m.usb_in(IN, 64, 0.5).unwrap(), b"hello from the camera\r\n");
    c.m.control_out(SET_LINE, &line_coding(115_200)).unwrap();
    let coding = c.m.control_in([0xa1, 0x21, 0, 0, 0, 0, 7, 0]).unwrap();
    assert_eq!(coding, line_coding(115_200));
    c.m.control_out(lines(3), &[]).unwrap();

    c.m.usb_out(OUT, b"abc", 0.5).unwrap();
    assert_eq!(c.m.usb_in(IN, 64, 0.5).unwrap(), b"ABC");
    // Whole packets, and more than fits in one
    for n in [1, 63, 64, 65, 128, 1000] {
        let sent: Vec<u8> = (0..n).map(|i| b'a' + (i % 26) as u8).collect();
        c.m.usb_out(OUT, &sent, 1.0).unwrap();
        let mut got = vec![];
        while got.len() < n {
            got.extend(c.m.usb_in(IN, 4096, 0.2).unwrap());
        }
        assert_eq!(got, sent.to_ascii_uppercase(), "{n} bytes");
    }
    // A request that the class does not know is refused, and the next one is served
    assert_eq!(c.m.control_in([0xa1, 0x77, 0, 0, 0, 0, 7, 0]), Err(Failure::Stall));
    assert_eq!(c.m.control_in([0x80, 6, 0, 1, 0, 0, 18, 0]).unwrap(), d.descriptor);
    assert_eq!(c.m.control_in([0x80, 6, 0, 1, 0, 0, 8, 0]).unwrap(), d.descriptor[..8]);
}

#[test]
fn serial_port_from_power_on() {
    let mut c = Camera::stock(None, 0);
    c.start(&app());
    c.m.plug_in_computer();
    let d = c.m.enumerated(3.0).unwrap();
    check(&mut c, &d);
}

#[test]
fn serial_port_after_the_stock_firmware() {
    let (mut c, d) = after_the_stock_firmware();
    check(&mut c, &d);
}

/// Text for a computer that never reads: the app goes on, and the text of the end comes when it reads at last.
#[test]
fn nobody_reads() {
    let (mut c, _) = after_the_stock_firmware();
    for _ in 0..40 {
        // Refused once all queues are full
        let _ = c.m.usb_out(OUT, &[b'x'; 256], 0.05);
    }
    let mut n = 0;
    while let Ok(d) = c.m.usb_in(IN, 64, 0.1) {
        n += d.len();
    }
    assert!(n > 4096, "{n}");
    c.m.usb_out(OUT, b"still there", 0.5).unwrap();
    assert_eq!(c.m.usb_in(IN, 64, 0.5).unwrap(), b"STILL THERE");
}

/// The port opened at 1200 bauds and closed: the stock firmware's disk comes back, with nobody at the camera.
#[test]
fn touch_for_the_next_app() {
    let (mut c, _) = after_the_stock_firmware();
    // Closed at another rate: nothing
    c.m.control_out(SET_LINE, &line_coding(9600)).unwrap();
    c.m.control_out(lines(3), &[]).unwrap();
    c.m.control_out(lines(0), &[]).unwrap();
    let before = c.m.bus.per.usb.host.unplugged;
    c.run(SECOND / 2);
    assert_eq!(c.m.bus.per.usb.host.unplugged, before);

    c.m.control_out(lines(3), &[]).unwrap();
    c.m.control_out(SET_LINE, &line_coding(1200)).unwrap();
    c.m.control_out(lines(2), &[]).unwrap();
    assert_eq!(after_an_unplug(&mut c, 8.0).id(), DISK);
    // And the next app
    c.start(&app());
    assert_eq!(after_an_unplug(&mut c, 3.0).id(), OURS);
}
