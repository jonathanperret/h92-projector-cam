//! The composite device of `h.usb.connect()`, with the emulator's computer at the other end of the cable.
use h92_app_tests::{Camera, SECOND, elf};
use h92emu::computer::{Device, Failure};

/// A request of the link, without its length
fn link(d: &Device, to_computer: bool, request: u8, value: u8) -> [u8; 6] {
    let c = &d.configuration;
    let mut at = 0;
    while c[at + 1] != 4 || c[at + 5..at + 7] != [0xff, 0x92] {
        at += c[at] as usize;
    }
    [0x41 | (to_computer as u8) << 7, request, value, 0, c[at + 2], 0]
}
fn get(c: &mut Camera, d: &Device, request: u8, most: u16) -> Result<Vec<u8>, Failure> {
    let [a, b] = most.to_le_bytes();
    let s = link(d, true, request, 0);
    c.m.control_in([s[0], s[1], s[2], s[3], s[4], s[5], a, b])
}
fn put(c: &mut Camera, d: &Device, request: u8, value: u8, data: &[u8]) -> bool {
    c.m.control_out(link(d, false, request, value), data).is_ok()
}
fn connected() -> (Camera, Device) {
    let mut c = Camera::with_app(None, &elf("usb_link", true));
    c.m.plug_in_computer();
    let d = c.m.enumerated(3.0).unwrap();
    (c, d)
}

#[test]
fn text_both_ways() {
    let (mut c, d) = connected();
    println!("{d:x?}");
    let length = u16::from_le_bytes([d.configuration[2], d.configuration[3]]);
    assert_eq!(length as usize, d.configuration.len());
    assert_eq!(get(&mut c, &d, 0, 64).unwrap(), b"H92\x01\x00\x10");
    assert_eq!(get(&mut c, &d, 1, 4096).unwrap(), b"hello from the camera\r\n");
    assert_eq!(get(&mut c, &d, 1, 4096).unwrap(), b"");
    // One packet; whole packets; the most of usb_device; what the driver receives by itself; the most that is kept
    for n in [1, 64, 128, 129, 192, 300, 512] {
        let sent: Vec<u8> = (0..n).map(|i| b'a' + (i % 26) as u8).collect();
        assert!(put(&mut c, &d, 2, 0, &sent), "{n} bytes");
        c.run(SECOND / 20);
        let expected = format!("{n}: {}\r\n", String::from_utf8(sent).unwrap().to_uppercase());
        assert_eq!(get(&mut c, &d, 1, 4096).unwrap(), expected.as_bytes());
    }
    // Refused: too much text, unknown requests, too long a request. The next one is served
    assert!(!put(&mut c, &d, 2, 0, &[b'x'; 4096]));
    assert!(!put(&mut c, &d, 0x7f, 0, &[]) && !put(&mut c, &d, 2, 0, &[b'x'; 4097]));
    assert!(get(&mut c, &d, 0x7f, 64).is_err());
    assert_eq!(get(&mut c, &d, 0, 64).unwrap(), b"H92\x01\x00\x10");
}

/// The camera leaves the bus when asked, and only then.
#[test]
fn leave() {
    let (mut c, d) = connected();
    assert!(!put(&mut c, &d, 3, 9, &[]));
    assert!(!c.m.usb_until(1.0, |m| m.bus.per.usb.host.device.is_none()).unwrap());
    assert!(put(&mut c, &d, 3, 1, &[]));
    assert!(c.m.usb_until(1.0, |m| m.bus.per.usb.host.device.is_none()).unwrap());
}
