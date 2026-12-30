//! The app `usb_speaker_probe` with the emulator's computer. The pipe that receives sound is a guess there (`usb.rs` of the
//! emulator): these tests are of the app and its tool, not of the hardware.
#[path = "pyusb/mod.rs"]
mod pyusb;
use h92_app_tests::{Camera, alone, elf};
use h92emu::computer::Endpoint;

/// As the emulator has it
const SOUND: u8 = 12;

fn camera() -> Camera {
    let mut m = alone(&elf("usb_speaker_probe"));
    m.bus.per.uart.echo = false;
    m.plug_in_computer();
    let mut c = Camera { m };
    c.m.enumerated(3.0).unwrap();
    c
}
fn ask(c: &mut Camera, what: u8, value: u8) {
    c.m.control_out([0x40, what, value, 0, 0, 0], &[]).unwrap();
}
fn counts(c: &mut Camera) -> Vec<u32> {
    let d = c.m.control_in([0xC0, 2, 0, 0, 0, 0, 128, 0]).unwrap();
    d[..44].as_chunks().0.iter().map(|w| u32::from_le_bytes(*w)).collect()
}
fn packets(n: u16) -> Vec<u8> {
    let one = |i: u16| [&[0xA5, 96][..], &i.to_le_bytes(), &(4..96).collect::<Vec<u8>>()].concat();
    (0..n).flat_map(one).collect()
}

#[test]
fn the_tool_finds_the_number() {
    let mut c = camera();
    pyusb::tool(&mut c, "usb_speaker_probe.py", &["numbers"]);
    assert!(c.m.usb_until(1.0, |m| m.bus.per.usb.host.device.is_none()).unwrap());
}

#[test]
fn both_ways_then_a_speaker() {
    let mut c = camera();
    c.m.set_interface(3, 1).unwrap();
    assert_eq!(c.m.set_interface(3, 8), Err(h92emu::computer::Failure::Stall));
    for way in [1, 2] {
        ask(&mut c, 5, way);
        c.m.usb_out(SOUND, &packets(20), 1.0).unwrap();
        c.m.usb_until(0.002, |_| false).unwrap();
        // Packets, bytes, right ones, missing ones
        assert_eq!(counts(&mut c)[..4], [20, 1920, 20, 0], "way {way}");
        ask(&mut c, 5, 0);
    }
    c.m.control_out([0x40, 6, SOUND, 4, 0, 0], &[]).unwrap();
    assert!(c.m.usb_until(1.0, |m| m.bus.per.usb.host.device.is_none()).unwrap());
    let d = c.m.enumerated(3.0).unwrap();
    let end = Endpoint {
        address: SOUND,
        kind: 1,
        largest: 96,
    };
    assert_eq!((d.endpoints(), d.configuration[4]), (vec![end], 5));
    c.m.set_interface(4, 1).unwrap();
    c.m.usb_out(SOUND, &[0x34, 0x12].repeat(480), 1.0).unwrap();
    c.m.usb_until(0.002, |_| false).unwrap();
    let n = counts(&mut c);
    assert_eq!((n[1], n[7]), (960, 0x1234));
}
