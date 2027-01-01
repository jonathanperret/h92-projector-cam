//! The probe for high speed, with the emulator's computer at the other end, and `tools/usb_speed.py` itself on it. It shows that
//! the probe, the driver's DMA and the tool agree with what is written of the controller: not that the controller does so.
mod pyusb;
use h92_app_tests::{Camera, SECOND, elf, stock_firmware, symbol};
use h92emu::cardimage;
use h92emu::computer::{Device, Speed, Transfer};
use h92emu::image::patch_usb_unlock;
use h92emu::periph::sdc::Card;
use pyusb::tool;

const PROBE: (u16, u16) = (0x1209, 0x0001);
const DISK: (u16, u16) = (0x1b3f, 0x8301);
/// Vendor requests of the probe: the log, to connect again, to leave
const LOG: u8 = 7;
const CONNECT: u8 = 3;
const LEAVE: u8 = 4;

fn next(c: &mut Camera, seconds: f64) -> Device {
    let gone = c.m.usb_until(2.0, |m| m.bus.per.usb.host.device.is_none());
    assert!(gone.unwrap(), "the device stays");
    c.m.enumerated(seconds).unwrap()
}
/// The probe in the place of the stock firmware's disk; `full_speed`: the computer has no more
fn probe(full_speed: bool) -> (Camera, Device) {
    probe_with(full_speed, &[])
}
/// Short limits, in ms, in the place of the probe's 8 and 25 s
const SOON: [(&str, u32); 2] = [("H92_PATIENCE", 800), ("H92_QUIET", 2000)];
fn probe_with(full_speed: bool, limits: &[(&str, u32)]) -> (Camera, Device) {
    let mut m = stock_firmware();
    patch_usb_unlock(&mut m.bus.per.flash.data).unwrap();
    m.bus.per.sdc.card = Some(Card::new(cardimage::with_files(&[]).unwrap()));
    m.bus.per.usb.host.full_speed = full_speed;
    m.power_button(true);
    let mut c = Camera { m };
    c.run(SECOND * 3 / 2);
    c.m.power_button(false);
    c.run(SECOND * 4);
    c.m.plug_in_computer();
    assert_eq!(c.m.enumerated(4.0).unwrap().id(), DISK);
    c.run(SECOND);
    let app = elf("usb_speed");
    c.m.take_over(&app).unwrap();
    for (name, ms) in limits {
        c.m.bus.poke32(symbol(&app, name), *ms);
    }
    // The link of every app may come first, which has no endpoints
    loop {
        let d = next(&mut c, 3.0);
        assert_eq!(d.id(), PROBE);
        if !ends(&d.configuration).is_empty() {
            return (c, d);
        }
    }
}
fn put(c: &mut Camera, request: u8, data: &[u8]) {
    c.m.control_out([0x40, request, 0, 0, 0, 0], data).unwrap();
}
fn descriptor(c: &mut Camera, kind: u8) -> Vec<u8> {
    c.m.control_in([0x80, 6, 0, kind, 0, 0, 255, 0]).unwrap()
}
/// Sizes of the packets and intervals in a configuration
fn ends(d: &[u8]) -> Vec<[u8; 4]> {
    let (mut at, mut found) = (0, vec![]);
    while at < d.len() {
        if d[at + 1] == 5 {
            found.push([d[at + 2], d[at + 4], d[at + 5], d[at + 6]]);
        }
        at += d[at] as usize;
    }
    assert_eq!((at, u16::from_le_bytes([d[2], d[3]]) as usize), (d.len(), at));
    found
}

#[test]
fn descriptors_at_high_speed() {
    descriptors(false);
}
#[test]
fn descriptors_at_full_speed() {
    descriptors(true);
}
/// `hub`: the computer has no more than full speed
fn descriptors(hub: bool) {
    // 10 ms in the endpoint's interval: at high speed 2^(7-1) microframes, 8 ms
    let full = vec![[0x81, 64, 0, 0], [2, 64, 0, 0], [0x86, 8, 0, 10]];
    let high = vec![[0x81, 0, 2, 0], [2, 0, 2, 0], [0x86, 8, 0, 7]];
    let (mut c, d) = probe(hub);
    let (speed, now, other) = match hub {
        false => (Speed::High, &high, &full),
        true => (Speed::Full, &full, &high),
    };
    assert_eq!(d.speed, speed);
    assert_eq!((d.configuration[1], &ends(&d.configuration)), (2, now));
    let o = descriptor(&mut c, 7);
    assert_eq!((o[1], &ends(&o)), (7, other));
    let q = descriptor(&mut c, 6);
    assert_eq!(q, [10, 6, 0x10, 2, 0, 0, 0, 64, 1, 0]);

    // Without high speed the driver says that there is no other
    put(&mut c, CONNECT, &[0; 8]);
    assert_eq!(next(&mut c, 3.0).speed, Speed::Full);
    assert!(c.m.control_in([0x80, 6, 0, 6, 0, 0, 10, 0]).is_err());
    put(&mut c, LEAVE, &[]);
    assert_eq!(next(&mut c, 10.0).id(), DISK);
}

/// Nobody asks anything: full speed, with the log of what was before, then the disk.
#[test]
fn back_by_itself() {
    let (mut c, d) = probe_with(false, &SOON);
    assert_eq!(d.speed, Speed::High);
    let quiet = c.m.usb_until(3.0, |m| m.bus.per.usb.host.device.is_none());
    assert!(quiet.unwrap());
    let d = c.m.enumerated(3.0).unwrap();
    assert_eq!((d.id(), d.speed), (PROBE, Speed::Full));
    let log = c.m.control_in([0xC0, LOG, 0, 0, 0, 0, 8, 0]).unwrap();
    assert_eq!((log[4], log[6]), (1, 1), "connected at high speed first: {log:?}");
    let quiet = c.m.usb_until(3.0, |m| m.bus.per.usb.host.device.is_none());
    assert!(quiet.unwrap());
    assert_eq!(c.m.enumerated(10.0).unwrap().id(), DISK);
}

/// High speed never comes up: the computer sees no device. After it has the cable again the probe is there at full speed;
/// if it still sees nothing, the disk.
#[test]
fn nothing_at_high_speed() {
    let (mut c, _) = probe_with(false, &SOON);
    put(&mut c, CONNECT, &[1, 0, 0, 0, 0, 0, 0, 0]);
    let gone = c.m.usb_until(2.0, |m| m.bus.per.usb.host.device.is_none());
    assert!(gone.unwrap());
    c.m.bus.per.usb.computer = false;
    c.run(SECOND);
    c.m.bus.per.usb.computer = true;
    let d = c.m.enumerated(3.0).unwrap();
    assert_eq!((d.id(), d.speed), (PROBE, Speed::Full));
    put(&mut c, CONNECT, &[1, 0, 0, 0, 0, 0, 0, 0]);
    let gone = c.m.usb_until(2.0, |m| m.bus.per.usb.host.device.is_none());
    assert!(gone.unwrap());
    c.m.bus.per.usb.computer = false;
    // Not at full speed either
    c.run(SECOND * 3 / 2);
    assert!(c.m.usb_until(3.0, |m| !m.bus.per.usb.connected()).unwrap());
    c.m.bus.per.usb.computer = true;
    assert_eq!(c.m.enumerated(8.0).unwrap().id(), DISK);
}

/// The tool itself: every byte right both ways, by the processor and by DMA, at both speeds, and the disk after it.
#[test]
fn the_tool() {
    let (mut c, _) = probe(false);
    let kinds = ["in,cpu,1024", "in,16384,65536", "out,cpu,1024", "out,16384,65536,blind"];
    tool(
        &mut c,
        "usb_speed.py",
        &[&["--stay", "--repeat", "20"][..], &kinds].concat(),
    );
    tool(&mut c, "usb_speed.py", &["untuned", "irq-enable", "high", "full"]);
    assert_eq!(next(&mut c, 10.0).id(), DISK);
}

/// The data of a request may come while the driver still deals with its set-up packet, or with the request before: none is
/// lost. The computer is not in step with the app: the waits make the packets come at many places in its loop.
#[test]
fn no_request_loses_its_data() {
    let (mut c, _) = probe(false);
    // From the computer, 512 bytes by the processor; they never come
    let start = |seed: u32| [1, 512, 512, seed].map(u32::to_le_bytes).concat();
    let mut lost = vec![];
    for i in 0..600 {
        c.m.run(1000 + 37 * i, &[], |_| {});
        // The result of the measurement before: a request from the computer follows one to it
        let mut requests = vec![Transfer::Control([0x40, 5, 0, 0, 0, 0, 16, 0], start(i as u32))];
        if i % 2 == 0 {
            requests.insert(0, Transfer::Control([0xC0, 6, 0, 0, 0, 0, 20, 0], vec![]));
        }
        for r in requests {
            if let Err(e) = c.m.usb_transfer(0, r, 0.05) {
                lost.push((i, e));
            }
        }
    }
    assert!(lost.is_empty(), "{} of 900 lost: {lost:?}", lost.len());
}
