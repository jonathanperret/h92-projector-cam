//! The composite device of `h.usb.connect()`, with the emulator's computer at the other end of the cable.
use h92_app_tests::disk::{command, move_blocks};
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

/// The choice of pictures, the pictures themselves, and the sensor off again when the computer has enough.
#[test]
fn webcam() {
    let mut c = Camera::with_app(None, &elf("usb_webcam", true));
    c.m.plug_in_computer();
    let d = c.m.enumerated(3.0).unwrap();
    println!("{:x?}", d.configuration);
    let ends: Vec<_> = d.endpoints().iter().map(|e| (e.address, e.kind, e.largest)).collect();
    assert_eq!(ends, [(0x85, 1, 256), (0x85, 1, 512), (0x81, 2, 64), (2, 2, 64)]);
    // No medium: nothing is lent
    assert!(!command(&mut c, &[0; 6], Ok(0)).1);
    let sense = command(&mut c, &[3, 0, 0, 0, 18, 0], Ok(18)).0;
    assert_eq!((sense[2], sense[12]), (2, 0x3a));
    let choice = c.m.control_in([0xa1, 0x81, 0, 1, 1, 0, 26, 0]).unwrap();
    assert_eq!(choice.len(), 26);
    assert_eq!(c.m.control_in([0xa1, 0x86, 0, 1, 1, 0, 1, 0]).unwrap(), [3]);
    for what in [1, 2] {
        c.m.control_out([0x21, 1, 0, what, 1, 0], &choice).unwrap();
    }
    assert!(c.m.control_in([0xa1, 0x81, 0, 2, 0, 1, 1, 0]).is_err());
    for time in 0..2 {
        c.m.set_interface(1, 2).unwrap();
        let pictures = c.m.usb_pictures(0x85, 3.0).unwrap();
        println!("{:?}", pictures.iter().map(Vec::len).collect::<Vec<_>>());
        assert!(pictures.len() > 5, "time {time}");
        for p in &pictures {
            assert!(p.starts_with(&[0xff, 0xd8]) && p.ends_with(&[0xff, 0xd9]));
        }
        c.m.set_interface(1, 0).unwrap();
        c.run(SECOND / 2);
        // The link works all the time
        let text = get(&mut c, &d, 1, 4096).unwrap();
        assert_eq!(text, b"pictures: true\r\npictures: false\r\n");
    }
}

/// The disk is read and written while the pictures of the webcam go by, and the link answers.
#[test]
fn everything_at_once() {
    let card: Vec<u8> = (0..4096 * 512).map(|i: u32| (i ^ i >> 9) as u8).collect();
    let mut c = Camera::with_app(Some(card.clone()), &elf("usb_share", true));
    c.m.plug_in_computer();
    let d = c.m.enumerated(3.0).unwrap();
    // Said once: this is not the disk of before
    assert!(!command(&mut c, &[0; 6], Ok(0)).1 && command(&mut c, &[0; 6], Ok(0)).1);
    c.m.set_interface(1, 2).unwrap();
    c.m.start_pictures(0x85);
    c.run(SECOND);
    let (mut now, start) = (card, c.m.cpu.steps);
    for i in 0..12u32 {
        let (block, n) = (100 + 50 * i, 40);
        let bytes = block as usize * 512..(block + n) as usize * 512;
        let (read, ok) = command(&mut c, &move_blocks(0x28, block, n as u16), Ok(bytes.len()));
        assert!(ok && read == now[bytes.clone()], "read {i}");
        let new: Vec<u8> = (0..bytes.len() as u32).map(|b| (b * 7 + i) as u8).collect();
        assert!(
            command(&mut c, &move_blocks(0x2a, block, n as u16), Err(&new)).1,
            "write {i}"
        );
        now[bytes].copy_from_slice(&new);
        assert_eq!(get(&mut c, &d, 0, 64).unwrap(), b"H92\x01\x00\x10");
    }
    let seconds = (c.m.cpu.steps - start) as f64 / SECOND as f64;
    let pictures = c.m.end_pictures().unwrap();
    println!("{} pictures; 480 kB of the disk in {seconds:.2} s", pictures.len());
    assert!(pictures.len() > 5);
    for p in &pictures {
        assert!(p.starts_with(&[0xff, 0xd8]) && p.ends_with(&[0xff, 0xd9]));
    }
    assert!(c.card() == now);
    c.m.set_interface(1, 0).unwrap();
    assert!(command(&mut c, &[0x1b, 0, 0, 0, 2, 0], Ok(0)).1);
    c.run(SECOND / 5);
    let text = get(&mut c, &d, 1, 4096).unwrap();
    assert!(text.ends_with(b"card back\r\n"), "{}", String::from_utf8_lossy(&text));
}
