//! The endpoint for sound, 7, with the emulator's computer. What the endpoint does here is partly a guess (`usb.rs` of the
//! emulator): these tests are of the programs, not of the hardware.
use h92_app_tests::{Camera, SECOND, elf, stock_firmware, symbol};
use h92emu::cardimage;
use h92emu::computer::Endpoint;
use h92emu::image::patch_usb_unlock;
use h92emu::periph::sdc::Card;

const SOUND: u8 = 0x87;
const FRAME: u64 = 1_000_000;
const DISK: (u16, u16) = (0x1b3f, 0x8301);
/// A request of the probe to itself, without data
const fn ask(what: u8, value: u16) -> [u8; 6] {
    let v = value.to_le_bytes();
    [0x40, what, v[0], v[1], 0, 0]
}

/// An app in the place of the stock firmware, whose disk can come back
fn after_the_stock_firmware(app: &str) -> Camera {
    let mut m = stock_firmware();
    patch_usb_unlock(&mut m.bus.per.flash.data).unwrap();
    m.bus.per.sdc.card = Some(Card::new(cardimage::with_files(&[]).unwrap()));
    m.power_button(true);
    let mut c = Camera { m };
    c.run(SECOND * 3 / 2);
    c.m.power_button(false);
    c.run(SECOND * 4);
    c.m.plug_in_computer();
    assert_eq!(c.m.enumerated(4.0).unwrap().id(), DISK);
    c.m.take_over(&elf(app)).unwrap();
    gone(&mut c, 1.0);
    c
}
fn gone(c: &mut Camera, seconds: f64) {
    assert!(c.m.usb_until(seconds, |m| m.bus.per.usb.host.device.is_none()).unwrap());
}

/// What `tools/usb_sound_probe.py` does
#[test]
fn probe() {
    let mut c = after_the_stock_firmware("usb_sound_probe");
    let d = c.m.enumerated(3.0).unwrap();
    assert_eq!(d.strings[1].as_deref(), Some("H92 sound probe"));
    let end = Endpoint {
        address: SOUND,
        kind: 1,
        largest: 256,
    };
    assert_eq!(d.endpoints(), [end; 2]);
    for setting in [1, 5] {
        c.m.set_interface(3, setting).unwrap();
        // rEPIFALTIF, bits 15:12
        let alt = c.m.control_in([0xC0, 1, 0x10, 0xD1, 0x74, 1, 4, 0]).unwrap();
        assert_eq!(alt[1] >> 4, setting);

        c.m.control_out(ask(5, 1), &[]).unwrap();
        let got = c.m.usb_stream(SOUND, FRAME, 0.05).unwrap();
        c.m.control_out(ask(5, 0), &[]).unwrap();
        assert!(got.len() >= 49 && got[1..].iter().all(Option::is_some), "{got:?}");
        for (a, b) in got.iter().flatten().zip(got.iter().flatten().skip(1)) {
            assert_eq!((a[0], a[1] as usize), (0xA5, a.len()));
            assert_eq!(b[2], a[2] + 1);
        }

        c.m.control_out(ask(6, 1024), &[]).unwrap();
        let got = c.m.usb_stream(SOUND, FRAME, 0.02).unwrap();
        let got: Vec<u8> = got.into_iter().flatten().flatten().collect();
        let want: Vec<u8> = (0..256u32).flat_map(|i| (0x5A00_0000 | i).to_le_bytes()).collect();
        // A packet of the stream may have waited: the switch empties the queue
        assert!(got == want);
        let counts = c.m.control_in([0xC0, 2, 0, 0, 0, 0, 16, 0]).unwrap();
        assert_eq!((counts[4], counts[8]), (4, 1));
        c.m.set_interface(3, 0).unwrap();
    }
    c.m.control_out(ask(4, 0), &[]).unwrap();
    gone(&mut c, 1.0);
    assert_eq!(c.m.enumerated(8.0).unwrap().id(), DISK);
}
#[test]
fn probe_leaves_by_itself() {
    let mut c = after_the_stock_firmware("usb_sound_probe");
    c.m.bus.poke32(symbol(&elf("usb_sound_probe"), "H92_QUIET"), 1500);
    c.m.enumerated(1.0).unwrap();
    gone(&mut c, 2.0);
    assert_eq!(c.m.enumerated(12.0).unwrap().id(), DISK);
}
