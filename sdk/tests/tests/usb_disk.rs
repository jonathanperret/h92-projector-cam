//! The card as a disk at both speeds of USB, with the emulator's computer, which queues the data behind each command as
//! an operating system does. The emulator's card takes no time: the speeds are those of USB and of our code alone.
use h92_app_tests::{Camera, SECOND, elf, noise};
use h92emu::computer::{Speed, Transfer};

const IN: u8 = 0x81;
const OUT: u8 = 2;
const MB: usize = 1_000_000;
/// Blocks in one command: several parts
const MANY: usize = 256;

/// The example `card_reader`; `hub`: something on the way has full speed only
fn disk(card: Vec<u8>, hub: bool) -> Camera {
    let mut c = Camera::with_app(Some(card), &elf("card_reader"));
    c.m.bus.per.usb.host.full_speed = hub;
    c.m.plug_in_computer();
    let want = if hub { Speed::Full } else { Speed::High };
    // The link of every app comes first, always at full speed
    let there = |m: &h92emu::machine::Machine| {
        let device = m.bus.per.usb.host.device.as_ref();
        device.is_some_and(|d| d.configuration.len() == 32 && d.speed == want)
    };
    assert!(c.m.usb_until(4.0, there).unwrap(), "{:?}", c.m.bus.per.usb.host.failed);
    c
}
fn wrapper(op: u8, block: usize, blocks: usize) -> Vec<u8> {
    let mut w = b"USBC\x01\x02\x03\x04".to_vec();
    w.extend((blocks as u32 * 512).to_le_bytes());
    w.extend([if op == 0x28 { 0x80 } else { 0 }, 0, 10, op, 0]);
    w.extend((block as u32).to_be_bytes());
    w.extend([0, (blocks >> 8) as u8, blocks as u8]);
    w.resize(31, 0);
    w
}
/// Queues the command, its data and the status at once, then waits: the data, and whether it worked
fn blocks(c: &mut Camera, block: usize, data: Result<usize, &[u8]>) -> (Vec<u8>, bool) {
    let host = &mut c.m.bus.per.usb.host;
    let (op, n) = data.map_or_else(|d| (0x2A, d.len() / 512), |n| (0x28, n));
    host.submit(OUT, Transfer::Out(wrapper(op, block, n), false));
    let moved = match data {
        Ok(n) => host.submit(IN, Transfer::In(n * 512)),
        Err(d) => host.submit(OUT, Transfer::Out(d.to_vec(), false)),
    };
    let status = host.submit(IN, Transfer::In(13));
    assert!(
        c.m.usb_until(5.0, |m| m.bus.per.usb.host.done(status)).unwrap(),
        "no status"
    );
    let host = &mut c.m.bus.per.usb.host;
    let got = host.outcome(moved).unwrap().unwrap();
    let status = host.outcome(status).unwrap().unwrap();
    assert_eq!(status[..8], *b"USBS\x01\x02\x03\x04");
    (got, status[12] == 0)
}
/// Bytes in the camera's time, in MB/s
fn rate(c: &Camera, since: u64, bytes: usize) -> f64 {
    let seconds = (c.m.cpu.steps - since) as f64 / SECOND as f64;
    println!("{bytes} bytes in {seconds:.3} s");
    bytes as f64 / MB as f64 / seconds
}

#[test]
fn both_speeds() {
    let card = noise(16384 * 512, 7);
    for hub in [false, true] {
        let mut c = disk(card.clone(), hub);
        let device = c.m.bus.per.usb.host.device.clone().unwrap();
        let (now, other) = if hub { (64, 512) } else { (512, 64) };
        let sizes: Vec<_> = device.endpoints().iter().map(|e| (e.address, e.largest)).collect();
        assert_eq!(sizes, [(IN, now), (OUT, now)]);
        // What it would be at the other speed
        let mut get = |kind| c.m.control_in([0x80, 6, 0, kind, 0, 0, 255, 0]).unwrap();
        assert_eq!(get(6), [10, 6, 0x10, 2, 0, 0, 0, 64, 1, 0]);
        let mut same = device.configuration.clone();
        same[1] = 7;
        for at in [22, 29] {
            same[at..at + 2].copy_from_slice(&(other as u16).to_le_bytes());
        }
        assert_eq!(get(7), same);

        // 8 MiB, about what macOS reads of a card of 32 GB before it shows it; a part of that at full speed
        let all = if hub { 2048 } else { 16384 };
        let start = c.m.cpu.steps;
        for at in (0..all).step_by(MANY) {
            let (d, ok) = blocks(&mut c, at, Ok(MANY));
            assert!(ok && d == card[at * 512..(at + MANY) * 512], "block {at}");
        }
        let read = rate(&c, start, all * 512);
        let new = noise(1024 * 512, 8);
        let start = c.m.cpu.steps;
        for at in (0..1024).step_by(MANY) {
            assert!(blocks(&mut c, 100 + at, Err(&new[at * 512..(at + MANY) * 512])).1);
        }
        let write = rate(&c, start, new.len());
        println!("{:?}: {read:.1} MB/s from the card, {write:.1} to it", device.speed);
        assert!(c.card()[..100 * 512] == card[..100 * 512]);
        assert!(c.card()[100 * 512..1124 * 512] == new);
        assert!(c.card()[1124 * 512..] == card[1124 * 512..]);
        // macOS gives up after 20 s
        assert!(hub || read > 10.0 && write > 5.0);
    }
}

/// The computer gives a command up half-way and resets the disk, by the request of the class or the whole bus: the next
/// commands work.
#[test]
fn reset_in_the_middle() {
    let card = noise(4096 * 512, 9);
    let mut c = disk(card.clone(), false);
    let data = noise(200 * 512, 10);
    for step in 0..12 {
        let write = step % 2 == 0;
        let host = &mut c.m.bus.per.usb.host;
        let op = if write { 0x2A } else { 0x28 };
        host.submit(OUT, Transfer::Out(wrapper(op, 1000, 200), false));
        let id = match write {
            // The rest never comes, not even the end of a part
            true => host.submit(OUT, Transfer::Out(data[..512 * (1 + 13 * step)].to_vec(), false)),
            false => host.submit(IN, Transfer::In(512 * (1 + 13 * step))),
        };
        assert!(c.m.usb_until(1.0, |m| m.bus.per.usb.host.done(id)).unwrap());
        if step % 4 < 2 {
            c.m.control_out([0x21, 0xFF, 0, 0, 0, 0], &[]).unwrap();
            for e in [IN, OUT] {
                c.m.control_out([2, 1, 0, 0, e, 0], &[]).unwrap();
            }
        } else {
            c.m.bus.per.usb.bus_reset(Speed::High);
            c.run(SECOND / 100);
            c.m.control_out([0, 9, 1, 0, 0, 0], &[]).unwrap();
        }
        let (d, ok) = blocks(&mut c, 0, Ok(100));
        assert!(ok && d == card[..100 * 512], "step {step}");
        assert!(blocks(&mut c, 2000, Err(&data)).1);
        assert!(c.card()[2000 * 512..2200 * 512] == data);
    }
}

/// The card goes in the middle of a transfer: the command fails, and the disk still answers.
#[test]
fn a_card_that_goes() {
    for hub in [false, true] {
        let mut c = disk(noise(4096 * 512, 11), hub);
        for write in [false, true] {
            let card = c.m.bus.per.sdc.card.take();
            let data = noise(200 * 512, 12);
            let way = if write { Err(&data[..]) } else { Ok(200) };
            assert!(!blocks(&mut c, 0, way).1);
            c.m.bus.per.sdc.card = card;
            // It may say once more that something has changed
            let _ = blocks(&mut c, 0, Ok(1));
            assert!(blocks(&mut c, 0, Ok(1)).1);
        }
    }
}
