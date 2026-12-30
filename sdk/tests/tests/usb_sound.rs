//! The endpoint for sound, 7, with the emulator's computer. What the endpoint does here is partly a guess (`usb.rs` of the
//! emulator): these tests are of the programs, not of the hardware.
use h92_app_tests::{Camera, SECOND, elf, stock_firmware};
use h92emu::cardimage;
use h92emu::computer::{Device, Endpoint};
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

/// The microphone's interfaces, in the descriptors: the second one
fn streaming(d: &Device) -> u8 {
    let c = &d.configuration;
    let mut at = 0;
    while c[at + 1] != 4 || c[at + 5..at + 7] != [1, 2] {
        at += c[at] as usize;
    }
    c[at + 2]
}
fn listening() -> (Camera, u8) {
    let mut c = Camera::with_app(None, &elf("usb_microphone"));
    c.m.plug_in_computer();
    let d = c.m.enumerated(3.0).unwrap();
    println!("{d:x?}");
    let length = u16::from_le_bytes([d.configuration[2], d.configuration[3]]);
    assert_eq!(length as usize, d.configuration.len());
    let end = Endpoint {
        address: SOUND,
        kind: 1,
        largest: 128,
    };
    assert_eq!(d.endpoints(), [end]);
    let interface = streaming(&d);
    (c, interface)
}
fn samples(packets: &[Option<Vec<u8>>]) -> Vec<i16> {
    let bytes = packets.iter().flatten().flat_map(|p| p.as_chunks().0);
    bytes.map(|b| i16::from_le_bytes(*b)).collect()
}
/// Bit 10 of the pace register: the converter runs.
fn runs(c: &Camera) -> bool {
    c.m.bus.per.latched(0xD000_0070) & 0x400 != 0
}
/// The app was told to draw the sign, and did
fn sign(c: &mut Camera) -> bool {
    c.said().lines().last() == Some("listening")
}
/// The emulator's tone has a period of 16 samples, whatever the rate: no sample is lost or doubled.
fn whole(s: &[i16]) -> bool {
    s.windows(17).all(|w| w[0] == w[16])
}

#[test]
fn computer_hears_the_tone() {
    let (mut c, i) = listening();
    c.run(SECOND);
    assert!(!runs(&c) && !sign(&mut c), "on before the computer asked");
    // Three clocks of the computer: the camera's, and 0.05 percent off either way
    for frame in [FRAME, 999_500, 1_000_500] {
        c.m.set_interface(i, 1).unwrap();
        let packets = c.m.usb_stream(SOUND, frame, 2.0).unwrap();
        assert!(runs(&c) && sign(&mut c));
        assert!(packets[1..].iter().all(Option::is_some), "a frame without a packet");
        let lengths = packets.iter().flatten().map(|p| p.len() / 2);
        assert!(lengths.clone().all(|n| (21..=24).contains(&n)), "{:?}", lengths.max());
        let s = samples(&packets);
        let start = s.iter().position(|s| *s != 0).expect("silence");
        println!("frame {frame}: {} samples, silence for {start}", s.len());
        assert!(start < 22_050 / 10, "{start}");
        assert!(whole(&s[start..]), "a gap");
        // As many as the converter gives, 22058.8 a second
        assert!((s.len() as f64 / 2.0 - 22_058.8).abs() < 200.0);
        // Closed: off at once
        c.m.set_interface(i, 0).unwrap();
        c.run(SECOND / 100);
        assert!(!runs(&c));
        assert!(c.m.usb_stream(SOUND, FRAME, 0.05).unwrap().iter().all(Option::is_none));
        c.run(SECOND);
        assert!(!sign(&mut c));
    }
}

#[test]
fn mute() {
    let (mut c, i) = listening();
    let control = i - 1;
    let ask = [0xA1, 0x81, 0, 1, control, 2, 1, 0];
    let set = [0x21, 0x01, 0, 1, control, 2];
    assert_eq!(c.m.control_in(ask).unwrap(), [0]);
    c.m.set_interface(i, 1).unwrap();
    assert!(
        samples(&c.m.usb_stream(SOUND, FRAME, 0.5).unwrap())
            .iter()
            .any(|s| *s != 0)
    );
    c.m.control_out(set, &[1]).unwrap();
    assert_eq!(c.m.control_in(ask).unwrap(), [1]);
    // A packet that waits in the controller's queue was made before
    let packets = c.m.usb_stream(SOUND, FRAME, 1.0).unwrap();
    assert!(samples(&packets[2..]).iter().all(|s| *s == 0) && packets.iter().all(Option::is_some));
    assert!(!runs(&c) && !sign(&mut c));
    c.m.control_out(set, &[0]).unwrap();
    assert!(
        samples(&c.m.usb_stream(SOUND, FRAME, 0.5).unwrap())
            .iter()
            .any(|s| *s != 0)
    );
    // Volume, or another part: refused
    assert!(c.m.control_in([0xA1, 0x81, 0, 2, control, 2, 2, 0]).is_err());
    assert!(c.m.control_in([0xA1, 0x81, 0, 1, control, 1, 1, 0]).is_err());
}

/// The computer keeps the input open and takes nothing, as when it sleeps; then the cable goes.
#[test]
fn off_when_nothing_is_taken() {
    let (mut c, i) = listening();
    c.m.set_interface(i, 1).unwrap();
    c.run(SECOND);
    assert!(!runs(&c), "on before the first packet was taken");
    c.m.usb_stream(SOUND, FRAME, 0.5).unwrap();
    assert!(runs(&c));
    c.run(SECOND);
    assert!(!runs(&c) && !sign(&mut c));
    let s = samples(&c.m.usb_stream(SOUND, FRAME, 1.0).unwrap());
    let half = &s[s.len() / 2..];
    assert!(whole(half) && half.iter().any(|s| *s != 0));
    c.m.bus.per.usb.computer = false;
    c.m.bus.per.sys.power = 0;
    c.run(SECOND);
    assert!(!runs(&c) && !sign(&mut c));
}

/// The app records for itself while the computer listens: both get what is theirs, and the computer's sound comes back.
#[test]
fn the_app_comes_first() {
    const OK: u32 = 1;
    let (mut c, i) = listening();
    c.m.set_interface(i, 1).unwrap();
    c.m.usb_stream(SOUND, FRAME, 0.5).unwrap();
    c.m.hold(Some(OK));
    c.m.usb_stream(SOUND, FRAME, 0.1).unwrap();
    c.m.hold(None);
    let packets = c.m.usb_stream(SOUND, FRAME, 1.4).unwrap();
    assert!(packets.iter().all(Option::is_some), "a frame without a packet");
    let said = c.said();
    let line = said.lines().find(|l| l.starts_with("own")).expect(&said);
    assert_eq!(line, "own recording Ok(()), whole true, high Some(8192)");
    let s = samples(&packets);
    let silent = s.iter().filter(|s| **s == 0).count();
    let end = &s[s.len() * 2 / 3..];
    println!("{silent} of {} samples are 0", s.len());
    assert!(
        s.windows(7000).any(|w| w.iter().all(|s| *s == 0)),
        "it heard the app's samples"
    );
    assert!(whole(end) && end.iter().any(|s| *s != 0));
}
