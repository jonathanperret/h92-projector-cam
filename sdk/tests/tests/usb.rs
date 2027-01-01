//! The USB driver and the serial port, with the emulator's computer at the other end of the cable.
use h92_app_tests::{Camera, SECOND, assert_loud, elf, open_music, song, stock_firmware};
use h92emu::cardimage;
use h92emu::computer::{Device, Failure, Speed};
use h92emu::image::{dumps_dir, load, patch_usb_unlock};
use h92emu::machine::{Machine, Stop};
use h92emu::periph::sdc::Card;

const OURS: (u16, u16) = (0x1209, 0x0001);
const DISK: (u16, u16) = (0x1b3f, 0x8301);
/// Endpoints of the serial port
const IN: u8 = 0x81;
const OUT: u8 = 2;
/// Set-up packets without their length: line coding, control lines
const SET_LINE: [u8; 6] = [0x21, 0x20, 0, 0, 0, 0];
const fn lines(dtr: u8) -> [u8; 6] {
    [0x21, 0x22, dtr, 0, 0, 0]
}

/// The stock firmware up to its home menu, with an empty card
fn stock(mut m: Machine) -> Camera {
    // As on the camera since its USB commands were unlocked: otherwise the H92 SDK's own loader comes in its place
    patch_usb_unlock(&mut m.bus.per.flash.data).unwrap();
    m.bus.per.sdc.card = Some(Card::new(cardimage::with_files(&[]).unwrap()));
    m.power_button(true);
    let mut c = Camera { m };
    c.run(SECOND * 3 / 2);
    c.m.power_button(false);
    c.run(SECOND * 4);
    c
}
fn line_coding(bauds: u32) -> Vec<u8> {
    let mut d = bauds.to_le_bytes().to_vec();
    d.extend([0, 0, 8]);
    d
}

/// The device goes, long enough for the computer to notice, and two more come. Gives the last one:
/// - of an app that takes the bus or the serial port, after the link that every app starts with;
/// - of the stock firmware, which disconnects once more by itself.
fn after_an_unplug(c: &mut Camera, seconds: f64) -> Device {
    let before = c.m.bus.per.usb.host.unplugged;
    assert!(
        c.m.usb_until(1.0, |m| m.bus.per.usb.host.device.is_none()).unwrap(),
        "no unplug"
    );
    let (mut wait, mut gaps) = (3.0, vec![]);
    loop {
        let (gone, times) = (c.m.cpu.steps, c.m.bus.per.usb.host.unplugged);
        let next = |m: &Machine| m.bus.per.usb.connected() || m.bus.per.usb.host.unplugged != times;
        assert!(c.m.usb_until(wait, next).unwrap(), "no connection");
        if c.m.bus.per.usb.host.unplugged != times {
            // The link came and went between two looks
            continue;
        }
        gaps.push(c.m.cpu.steps - gone);
        let end = |m: &Machine| m.bus.per.usb.host.device.is_some() || m.bus.per.usb.host.unplugged != times;
        assert!(c.m.usb_until(seconds, end).unwrap(), "no device");
        if c.m.bus.per.usb.host.unplugged == times {
            break;
        }
        wait = seconds;
    }
    assert_eq!(c.m.bus.per.usb.host.unplugged, before + 2);
    let d = c.m.enumerated(0.0).unwrap();
    if d.id() != OURS {
        // How long its second one lasts is the stock firmware's own affair
        gaps.truncate(1);
    }
    assert!(gaps.iter().all(|g| *g > SECOND / 5), "{gaps:?}");
    d
}

/// The stock firmware in its disk mode, then the app in its place
fn after_the_stock_firmware() -> (Camera, Device) {
    app_after(stock_firmware())
}
fn app_after(m: Machine) -> (Camera, Device) {
    let mut c = stock(m);
    c.m.plug_in_computer();
    assert_eq!(c.m.enumerated(4.0).unwrap().id(), DISK);
    c.run(SECOND);
    c.m.take_over(&elf("usb_serial")).unwrap();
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
    // A packet at most: one that waits for the computer keeps the next one out, since both ways share a queue
    for n in [1, 63, 64] {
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
    let mut c = Camera::with_app(None, &elf("usb_serial"));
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
    for _ in 0..10 {
        // Refused while the text of before waits
        let _ = c.m.usb_out(OUT, &[b'x'; 256], 0.05);
    }
    while c.m.usb_in(IN, 64, 0.1).is_ok() {}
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

    touch(&mut c);
    assert_eq!(after_an_unplug(&mut c, 8.0).id(), DISK);
    // And the next app
    c.m.take_over(&elf("usb_serial")).unwrap();
    assert_eq!(after_an_unplug(&mut c, 3.0).id(), OURS);
}
fn touch(c: &mut Camera) {
    c.m.control_out(lines(3), &[]).unwrap();
    c.m.control_out(SET_LINE, &line_coding(1200)).unwrap();
    c.m.control_out(lines(2), &[]).unwrap();
}

/// The stock firmware that an app has started plays music as ever. With a cable in it only shows its USB screen, and it
/// switches off when the cable goes: so that goes before the start.
#[test]
fn music_after_a_touch() {
    let (mut c, _) = after_the_stock_firmware();
    c.m.insert_card(&[song()]).unwrap();
    touch(&mut c);
    c.m.take_sound();
    c.m.bus.log.entries.clear();
    assert_eq!(c.m.run(3 * SECOND, &[0], |_| {}), Stop::Breakpoint(0));
    c.m.bus.per.usb.computer = false;
    c.m.bus.per.sys.power = 0;
    c.run(SECOND * 6);
    open_music(&mut c.m);
    assert_loud(&mut c.m);
}

/// The disk comes back with the start-up sound, and also when a random number leaves the sound out: the USB screen then
/// opens before the card is ready.
#[test]
fn touch_with_and_without_the_start_up_sound() {
    let (mut c, _) = app_after(stock_firmware());
    touch(&mut c);
    c.m.take_sound();
    assert_eq!(after_an_unplug(&mut c, 8.0).id(), DISK);
    assert!(c.m.take_sound().iter().any(|s| *s != 0));

    let dump = |name| load(&dumps_dir().join(name)).unwrap();
    let copy = Machine::from_reset(dump("bootrom.bin"), dump("flash.bin"));
    let (mut c, _) = app_after(copy);
    let mut silent = 0;
    for i in 0..12 {
        touch(&mut c);
        c.m.take_sound();
        assert_eq!(after_an_unplug(&mut c, 8.0).id(), DISK, "touch {i}");
        silent += c.m.take_sound().iter().all(|s| *s == 0) as u32;
        c.run(SECOND / 100 * (i + 1));
        c.m.take_over(&elf("usb_serial")).unwrap();
        assert_eq!(after_an_unplug(&mut c, 3.0).id(), OURS);
    }
    println!("{silent} starts of 12 without the sound");
    assert!((1..12).contains(&silent));
}

/// How the card is while the stock firmware starts again
#[derive(Clone, Copy, Debug)]
enum CardIs {
    /// Not in, or put in so many seconds after the start: the disk does not wait for more than some 8
    Absent(Option<f64>),
    /// In, but not ready before so many milliseconds after each reset
    Slow(u64),
    /// In, with nothing on it that can be mounted; a good one after 3 s
    Unreadable,
}

/// Whatever the card does, the disk comes and never the webcam, its memory commands work, and the next app starts. From the
/// interrupt (the touch) and from `main` (a button). The start-up sound is left out here, as in one start of four of
/// some cameras, so that the USB screen opens before any card is ready; and what the stock firmware does not clear
/// itself is not 0.
#[test]
fn the_disk_whatever_the_card() {
    use CardIs::*;
    let good = || Card::new(cardimage::with_files(&[]).unwrap());
    let app = std::fs::read(h92_app_tests::built("test-apps", "--bin", "reachable")).unwrap();
    let cards = [
        Absent(None),
        Absent(Some(0.5)),
        Absent(Some(1.0)),
        Absent(Some(3.0)),
        Absent(Some(6.0)),
        Absent(Some(10.0)),
        Slow(100),
        Slow(400),
        Slow(900),
        Unreadable,
    ];
    for (card, from_main) in cards.into_iter().flat_map(|c| [(c, false), (c, true)]) {
        println!("{card:?}, from main: {from_main}");
        let mut c = stock(stock_firmware());
        c.m.plug_in_computer();
        assert_eq!(c.m.enumerated(4.0).unwrap().id(), DISK);
        c.m.take_over(&app).unwrap();
        after_an_unplug(&mut c, 3.0);
        let later = match card {
            Absent(at) => {
                c.m.bus.per.sdc.card = None;
                at
            }
            Slow(ms) => {
                c.m.bus.per.sdc.wake_up = 144_000 * ms;
                None
            }
            Unreadable => {
                c.m.bus.per.sdc.card = Some(Card::new(vec![0; 4096 * 512]));
                Some(3.0)
            }
        };
        if from_main {
            c.m.hold(Some(2));
        } else {
            touch(&mut c);
        }
        let stop = c.m.run(3 * SECOND, &[0], |_| {});
        assert_eq!(stop, Stop::Breakpoint(0));
        c.m.hold(None);
        let start = c.m.cpu.steps;
        // The program leaves by the interrupt too
        assert_eq!(c.m.cpu.cpsr() & 0x1f, 0x12);
        c.m.bus.poke(0x12_b000, &vec![0xa5; 0x70_0000]);
        c.m.bus.poke32(0x6_5b0c, 0xe3a0_0000);
        c.m.bus.poke32(0x6_5b10, 0xea00_0021);
        if let Some(seconds) = later {
            c.run((seconds * SECOND as f64) as u64);
            c.m.bus.per.sdc.card = Some(good());
        }
        assert_eq!(c.m.enumerated(9.0).unwrap().id(), DISK);
        println!(
            "disk {:.2} s after the start",
            (c.m.cpu.steps - start) as f64 / SECOND as f64
        );
        c.run(2 * SECOND);
        assert_eq!(c.m.enumerated(3.0).unwrap().id(), DISK);
        memory_commands(&mut c);
        if matches!(card, Absent(Some(10.0))) {
            // It belongs to the computer: the stock firmware has made no folders on it
            assert!(c.card() == cardimage::with_files(&[]).unwrap());
        }
        // The card, if there is one, is there for the computer
        let has = c.m.bus.per.sdc.card.is_some();
        c.run(3 * SECOND);
        scsi_at(&mut c, 2, &[0; 6], Ok(0)); // may say that the card has changed
        assert_eq!(scsi_at(&mut c, 2, &[0; 6], Ok(0)).1, has);
        c.m.take_over(&elf("usb_serial")).unwrap();
        assert_eq!(after_an_unplug(&mut c, 3.0).id(), OURS);
    }
}
/// Between the end of the connection and the stock firmware's start nothing uses the controller any more, whose transceiver is
/// off: neither after the computer's request nor after a call of the program. On the camera only the first is known to work.
#[test]
fn the_controller_is_left_alone_before_the_restart() {
    const TRANSCEIVER: u32 = 0xD000_0008;
    const CONTROLLER: std::ops::Range<u32> = 0xD110_0000..0xD110_1000;
    let app = std::fs::read(h92_app_tests::built("test-apps", "--bin", "leaves")).unwrap();
    for from_main in [false, true] {
        let mut c = stock(stock_firmware());
        c.m.plug_in_computer();
        assert_eq!(c.m.enumerated(4.0).unwrap().id(), DISK);
        c.m.take_over(&app).unwrap();
        c.run(SECOND);
        assert_eq!(c.m.enumerated(3.0).unwrap().id(), OURS);
        c.m.bus.log.record = Some(vec![]);
        if from_main {
            c.m.hold(Some(2));
        } else {
            // The link's request to leave for the loader
            c.m.control_out([0x41, 3, 1, 0, 0, 0], &[]).unwrap();
        }
        assert_eq!(c.m.run(3 * SECOND, &[0], |_| {}), Stop::Breakpoint(0));
        let all = c.m.bus.log.record.take().unwrap();
        let off = |a: &h92emu::log::Access| a.write && a.addr == TRANSCEIVER && a.value & 0x8100 == 0x8100;
        let after = &all[all.iter().rposition(off).expect("the transceiver goes off")..];
        assert!(all.iter().any(|a| CONTROLLER.contains(&a.addr)));
        let used = after.iter().filter(|a| CONTROLLER.contains(&a.addr)).count();
        println!("from main: {from_main}, {used} accesses of {}", after.len());
        assert_eq!(used, 0, "from main: {from_main}");
    }
}
/// The stock firmware's vendor commands: the greeting, a word written and read back
fn memory_commands(c: &mut Camera) {
    let at = 0x70_0000u32.to_be_bytes();
    let command = |op: [u8; 2], a: &[u8]| {
        let mut b = op.to_vec();
        b.extend(a);
        b.resize(14, 0);
        b.extend(b"GP");
        b
    };
    let seven = [1, 2, 3, 4, 5, 6, 7];
    let answer = (seven.iter().map(|b| *b as u16).sum::<u16>() ^ 0x4750).to_be_bytes();
    let got = scsi_at(c, 2, &command([0xf0, 0xf0], &seven), Ok(2));
    assert_eq!(got, (answer.to_vec(), true));
    let word = [0x12, 0x34, 0x56, 0x78];
    assert!(scsi_at(c, 2, &command([0xfd, 0x2a], &at), Err(&word)).1);
    assert_eq!(c.m.bus.peek32(0x70_0000), 0x1234_5678);
    let got = scsi_at(c, 2, &command([0xfd, 0x28], &at), Ok(4));
    assert_eq!(got, (word.to_vec(), true));
}

/// A command to a disk, with data to the computer (`Ok(length)`) or from it: the data, and whether it worked
fn scsi(c: &mut Camera, command: &[u8], data: Result<usize, &[u8]>) -> (Vec<u8>, bool) {
    scsi_at(c, OUT, command, data)
}
fn scsi_at(c: &mut Camera, out: u8, command: &[u8], data: Result<usize, &[u8]>) -> (Vec<u8>, bool) {
    let length = data.unwrap_or_else(|d| d.len());
    let mut w = b"USBC\x01\x02\x03\x04".to_vec();
    w.extend((length as u32).to_le_bytes());
    w.extend([(data.is_ok() as u8) << 7, 0, command.len() as u8]);
    w.extend(command);
    w.resize(31, 0);
    c.m.usb_out(out, &w, 1.0).unwrap();
    let got = match data {
        Ok(0) => vec![],
        Ok(n) => c.m.usb_in(IN, n, 2.0).unwrap(),
        Err(d) => c.m.usb_out(out, d, 2.0).unwrap(),
    };
    let status = c.m.usb_in(IN, 13, 2.0).unwrap();
    assert_eq!(status[..8], *b"USBS\x01\x02\x03\x04");
    let rest = u32::from_le_bytes(status[8..12].try_into().unwrap()) as usize;
    if data.is_ok() {
        assert_eq!(rest, length - got.len());
    }
    (got, status[12] == 0)
}
fn move_blocks(command: u8, block: u32, n: u16) -> Vec<u8> {
    let mut c = vec![command, 0];
    c.extend(block.to_be_bytes());
    c.push(0);
    c.extend(n.to_be_bytes());
    c.push(0);
    c
}

#[test]
fn card_reader() {
    let card: Vec<u8> = (0..4096 * 512).map(|i: u32| (i ^ i >> 9) as u8).collect();
    let mut c = Camera::with_app(Some(card.clone()), &elf("card_reader"));
    c.m.plug_in_computer();
    let d = c.m.enumerated(3.0).unwrap();
    assert_eq!((d.id(), d.configuration.len()), (OURS, 32));
    assert_eq!(c.m.control_in([0xa1, 0xfe, 0, 0, 0, 0, 1, 0]).unwrap(), [0]);

    let (id, ok) = scsi(&mut c, &[0x12, 0, 0, 0, 36, 0], Ok(36));
    assert!(ok && id.len() == 36 && id[8..].starts_with(b"H92 SDK "));
    assert!(scsi(&mut c, &[0; 6], Ok(0)).1);
    // Shorter than asked for
    assert_eq!(
        scsi(&mut c, &[0x1a, 0, 0x3f, 0, 192, 0], Ok(192)),
        (vec![3, 0, 0, 0], true)
    );
    let size = scsi(&mut c, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], Ok(8));
    assert_eq!(size, (vec![0, 0, 0x0f, 0xff, 0, 0, 2, 0], true));

    let (read, ok) = scsi(&mut c, &move_blocks(0x28, 100, 40), Ok(40 * 512));
    assert!(ok && read == card[100 * 512..140 * 512]);
    let new: Vec<u8> = (0..33 * 512).map(|i: u32| (i * 7) as u8).collect();
    assert!(scsi(&mut c, &move_blocks(0x2a, 200, 33), Err(&new)).1);
    assert!(c.card()[200 * 512..233 * 512] == new);
    assert!(c.card()[..200 * 512] == card[..200 * 512] && c.card()[233 * 512..] == card[233 * 512..]);

    // Beyond the end, both ways; what went wrong; an unknown command; and all is well after
    assert_eq!(scsi(&mut c, &move_blocks(0x28, 4095, 2), Ok(1024)), (vec![], false));
    let sense = scsi(&mut c, &[3, 0, 0, 0, 18, 0], Ok(18)).0;
    assert_eq!((sense[2], sense[12]), (5, 0x21));
    assert!(!scsi(&mut c, &move_blocks(0x2a, 4095, 2), Err(&new[..1024])).1);
    assert!(!scsi(&mut c, &[0xf0; 10], Ok(0)).1);
    assert_eq!(scsi(&mut c, &move_blocks(0x28, 4095, 1), Ok(512)).0, card[4095 * 512..]);

    c.m.bus.per.sdc.card = None;
    assert!(!scsi(&mut c, &[0; 6], Ok(0)).1);
    assert!(scsi(&mut c, &[0x1b, 0, 0, 0, 2, 0], Ok(0)).1);
    c.until_said(SECOND, "Ejected");
}

/// The app `usb_probe` in the place of the stock firmware
fn probe() -> Camera {
    let mut c = stock(stock_firmware());
    c.m.plug_in_computer();
    assert_eq!(c.m.enumerated(4.0).unwrap().id(), DISK);
    c.run(SECOND);
    c.m.take_over(&elf("usb_probe")).unwrap();
    assert_eq!(after_an_unplug(&mut c, 3.0).id(), OURS);
    c
}
/// What `tools/usb_probe.py` asks of it
#[test]
fn probe_answers_and_leaves() {
    let mut c = probe();
    // rUDC_STATUS, at 0xD11003B8: full speed
    let status = c.m.control_in([0xc0, 1, 0x10, 0xd1, 0xb8, 3, 4, 0]).unwrap();
    assert!(status[0] & 2 != 0, "{status:x?}");
    c.m.control_out([0x40, 3, 0, 0, 0, 0], b"probe!").unwrap();
    assert_eq!(c.m.usb_in(IN, 64, 0.5).unwrap(), b"probe!");
    c.m.usb_out(OUT, b"to the camera", 0.5).unwrap();
    let counts = c.m.control_in([0xc0, 2, 0, 0, 0, 0, 16, 0]).unwrap();
    assert_eq!(counts, [1, 0, 1, 13].map(u32::to_le_bytes).concat());
    c.m.control_out([0x40, 4, 0, 0, 0, 0], &[]).unwrap();
    assert_eq!(after_an_unplug(&mut c, 8.0).id(), DISK);
}
/// Nobody asks it anything: it leaves by itself.
#[test]
fn probe_leaves_by_itself() {
    let mut c = probe();
    assert!(c.m.usb_until(22.0, |m| m.bus.per.usb.host.device.is_none()).unwrap());
    assert_eq!(c.m.enumerated(12.0).unwrap().id(), DISK);
}
