//! The endpoint for sound, 7, with the emulator's computer. What the endpoint does here is partly a guess (`usb.rs` of the
//! emulator): these tests are of the programs, not of the hardware.
use h92_app_tests::{Camera, SECOND, elf, stock_firmware};
use h92emu::cardimage;
use h92emu::computer::Endpoint;
use h92emu::image::patch_usb_unlock;
use h92emu::periph::sdc::Card;
use h92emu::periph::usb::Speed;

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
    m.power_key(true);
    let mut c = Camera { m };
    c.run(SECOND * 3 / 2);
    c.m.power_key(false);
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

/// The lists that `tools/usb_sound_probe.py` sends: the stock firmware's two orders, and the speed
#[test]
fn probe() {
    const CTL: u32 = 0x1C0;
    let list = |c: &mut Camera, n: u16, steps: &[(u32, u32, u32)]| {
        let b: Vec<u8> = steps
            .iter()
            .flat_map(|s| [s.0 << 16 | s.1, s.2])
            .flat_map(u32::to_le_bytes)
            .collect();
        c.m.control_out(ask(6, n), &b).unwrap();
    };
    let mut c = after_the_stock_firmware("usb_sound_probe");
    for high in [false, true] {
        let d = c.m.enumerated(3.0).unwrap();
        assert_eq!(d.strings[1].as_deref(), Some("H92 sound probe"));
        assert_eq!(d.speed == Speed::High, high);
        assert_eq!(d.endpoints().iter().filter(|e| e.address == SOUND).count(), 4);
        c.m.set_interface(3, 5).unwrap();
        // rEPIFALTIF, bits 15:12
        assert_eq!(c.m.control_in([0xC0, 1, 0x10, 0xD1, 0x74, 1, 4, 0]).unwrap()[1] >> 4, 5);

        // By the processor, at each flag 23
        let packet = [(1, CTL, 9), (1, CTL, 0x80), (2, CTL, 0x80), (5, 0x1CC, 44)];
        list(&mut c, 0, &packet);
        list(&mut c, 1, &packet);
        c.m.control_out(ask(5, 0x80), &[]).unwrap();
        let got = c.m.usb_stream(SOUND, FRAME, 0.05).unwrap();
        c.m.control_out(ask(7, 0), &[]).unwrap();
        assert!(got.len() >= 49 && got[1..].iter().all(Option::is_some), "{got:?}");
        for (a, b) in got.iter().flatten().zip(got.iter().flatten().skip(1)) {
            assert_eq!((a[0], a[1], a.len()), (0xA5, 44, 44));
            assert_eq!(b[2], a[2] + 1);
        }

        // By DMA
        let dma = [
            (2, CTL, 9),
            (1, CTL, 0x80),
            (2, CTL, 0x80),
            (1, CTL, 9),
            (6, 0xC, 0),
            (1, 8, 1024),
            (1, 8, 1 << 31),
        ];
        list(&mut c, 0, &dma);
        c.m.control_out(ask(5, 0), &[]).unwrap();
        let got = c.m.usb_stream(SOUND, FRAME, 0.02).unwrap();
        let got: Vec<u8> = got.into_iter().flatten().flatten().collect();
        let want: Vec<u8> = (0..256u32).flat_map(|i| (0x5A00_0000 | i).to_le_bytes()).collect();
        assert!(got == want);
        let counts = c.m.control_in([0xC0, 2, 0, 0, 0, 0, 16, 0]).unwrap();
        assert_eq!((counts[4], counts[8]), (4, 1));
        c.m.control_out(ask(if high { 4 } else { 8 }, 1), &[]).unwrap();
        gone(&mut c, 1.0);
    }
    assert_eq!(c.m.enumerated(8.0).unwrap().id(), DISK);
}
#[test]
fn probe_leaves_by_itself() {
    let mut c = after_the_stock_firmware("usb_sound_probe");
    c.m.enumerated(3.0).unwrap();
    gone(&mut c, 22.0);
    assert_eq!(c.m.enumerated(12.0).unwrap().id(), DISK);
}
