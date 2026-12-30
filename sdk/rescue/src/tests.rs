use super::*;
use usb_link::wire::{BEGIN, PUT, START};
use versions::chip::{file, seal, some, Chip};
use versions::{word, PROGRAM, RESCUE};

struct Memory(Vec<u8>);
impl Store for Memory {
    fn room(&self) -> usize {
        0x50_0000
    }
    fn begin(&mut self, size: usize) -> bool {
        self.0 = vec![0; size];
        true
    }
    fn image(&mut self) -> &mut [u8] {
        &mut self.0
    }
}
impl Board for Chip {
    fn has_stock_disk(&self) -> bool {
        !is_laid_out(self.contents())
    }
}
type R = Rescue<Chip, Memory>;
fn with(flash: Chip) -> R {
    Rescue::new(flash, [1, 2, 3], Memory(vec![]))
}
/// A camera with our firmware, and with this program
fn ours() -> Chip {
    let mut c = Chip::blank();
    c.lay_out();
    c.put_rescue(&some(9));
    c
}
fn send(r: &mut R, d: &[u8]) {
    assert!(r.take(BEGIN, 0, &(d.len() as u32).to_le_bytes()));
    for (i, part) in d.chunks(4096).enumerate() {
        assert!(r.take(PUT, 16 * i as u16, part));
    }
}
fn status(r: &mut R) -> [u8; 64] {
    let mut a = [0; 64];
    assert_eq!(r.give(STATUS, 0, &mut a), Some(64));
    a
}
fn outcome(r: &mut R) -> u8 {
    status(r)[19]
}
/// State and number of the slots
fn slots(r: &mut R) -> [(u8, u32); 2] {
    let a = status(r);
    [32, 48].map(|at| (a[at], word(&a, at + 4)))
}
fn install(r: &mut R, program: &[u8]) -> u8 {
    send(r, &file(program));
    assert!(r.take(INSTALL, 0, &[]));
    while r.is_writing() {
        r.step();
    }
    outcome(r)
}

#[test]
fn how_it_stands() {
    let r = &mut with(Chip::blank());
    let a = status(r);
    assert!(a.starts_with(env!("CARGO_PKG_VERSION").as_bytes()));
    assert_eq!(a[16..], [&[0; 12][..], &[1, 2, 3, 0], &[0; 32]].concat());
    let mut c = ours();
    c.put(Part::First, 7, &some(1));
    c.put(Part::Second, 8, &some(2));
    c.data[Part::Second.range().start + PROGRAM + 100] ^= 1;
    let r = &mut with(c);
    let a = status(r);
    assert_eq!(a[16..20], [1, 1, 0, 0]);
    assert_eq!(slots(r), [(2, 7), (1, 8)]);
    assert_eq!(
        (word(&a, 40) as usize, word(&a, 44)),
        (some(1).len(), versions::Crc::of(&some(1)))
    );
    // Cut to what the computer asks for
    assert_eq!(r.give(STATUS, 0, &mut [0; 8]), Some(8));
    assert_eq!(r.give(HELLO, 0, &mut [0; 64]), Some(6));
}

#[test]
fn a_version() {
    let r = &mut with(ours());
    assert_eq!(install(r, &some(1)), 1);
    assert_eq!(slots(r), [(2, 1), (0, 0)]);
    assert_eq!(install(r, &some(2)), 1);
    assert_eq!(slots(r), [(2, 1), (2, 2)]);
    assert!(r.flash.starts() == Some(&some(2)[..]));
    assert_eq!(install(r, &some(3)), 1);
    assert_eq!(slots(r), [(2, 3), (2, 2)]);
    // The one before again
    assert!(r.take(FIRST, 1, &[]) && outcome(r) == 1);
    assert_eq!(slots(r), [(2, 3), (2, 4)]);
    assert!(r.flash.starts() == Some(&some(2)[..]));
    assert!(!r.take(FIRST, 2, &[]) && !r.take(INSTALL, 1, &[]));
}

#[test]
fn while_it_writes() {
    let r = &mut with(ours());
    send(r, &file(&some(1)));
    assert!(r.take(INSTALL, 0, &[]));
    r.step();
    let a = status(r);
    assert_eq!((a[18], a[19], word(&a, 20) as usize), (1, 0, SECTOR - PROGRAM));
    assert_eq!((word(&a, 24) as usize, slots(r)), (some(1).len(), [(3, 0), (0, 0)]));
    // The file stays, and the program too
    for (request, value, d) in [
        (BEGIN, 0, &[1, 0, 0, 0][..]),
        (PUT, 0, &[1]),
        (START, 0, &[0; 8]),
        (INSTALL, 0, &[]),
        (FIRST, 0, &[]),
        (BLANK_SETTINGS, 0, b"settings"),
        (LEAVE, 3, &[]),
    ] {
        assert!(!r.take(request, value, d), "{request:#x}");
    }
    assert_eq!(r.leave(1000), None);
    while r.is_writing() {
        r.step();
    }
    assert!(outcome(r) == 1 && r.flash.starts() == Some(&some(1)[..]));
    assert!(r.take(LEAVE, 3, &[]) && r.leave(0).is_none() && r.leave(100) == Some(Leave::Restart));
    assert!(!r.take(LEAVE, 1, &[]) && !r.take(LEAVE, 9, &[]));
}

#[test]
fn files_that_are_refused() {
    let r = &mut with(ours());
    let none = |r: &mut R, expected: Outcome| {
        assert!(!r.take(INSTALL, 0, &[]) && outcome(r) == expected as u8 && !r.is_writing());
        assert_eq!(r.flash.operations, 0);
    };
    none(r, Outcome::NoFile);
    send(r, b"short");
    none(r, Outcome::NoFile);
    send(r, &some(1));
    none(r, Outcome::Foreign);
    let good = file(&some(1));
    send(r, &good[..good.len() - 4]);
    none(r, Outcome::Damaged);
    let mut bad = good.clone();
    bad[9000] ^= 4;
    send(r, &bad);
    none(r, Outcome::Damaged);
    let mut other = good.clone();
    other[8] = b'K';
    seal(&mut other);
    send(r, &other);
    none(r, Outcome::Foreign);
}

/// On a camera with another flash than ours nothing is ever written.
#[test]
fn the_stock_firmwares_flash() {
    let mut c = Chip::blank();
    c.data[..0x1000].fill(0x5A);
    let r = &mut with(c);
    let before = r.flash.data.clone();
    send(r, &file(&some(1)));
    assert!(!r.take(INSTALL, 0, &[]) && outcome(r) == 2);
    assert!(!r.take(FIRST, 0, &[]) && !r.take(BLANK_SETTINGS, 0, b"settings") && outcome(r) == 2);
    r.step();
    assert!(r.flash.operations == 0 && r.flash.data == before);
    assert_eq!(status(r)[16], 0);
}

#[test]
fn settings() {
    let mut c = ours();
    let all = Part::Settings.range();
    c.data[all.start - 1..all.end + 1].fill(5);
    let r = &mut with(c);
    assert!(!r.take(BLANK_SETTINGS, 0, b"") && r.flash.operations == 0);
    assert!(r.take(BLANK_SETTINGS, 0, b"settings") && outcome(r) == 1);
    assert!(r.flash.data[all.clone()].iter().all(|b| *b == 0xFF));
    assert_eq!((r.flash.data[all.start - 1], r.flash.data[all.end]), (5, 5));
}

/// The power fails at every moment: the version that was whole starts, this program is untouched, and a second try works.
#[test]
fn cut_short() {
    for cut in 0.. {
        let mut c = ours();
        c.put(Part::Second, 5, &some(1));
        c.cut = Some(cut);
        let r = &mut with(c);
        if install(r, &some(2)) == Outcome::Done as u8 {
            assert!(cut > 5);
            break;
        }
        assert_eq!(outcome(r), Outcome::Failed as u8);
        assert!(r.flash.starts() == Some(&some(1)[..]) && !r.load.locked);
        r.flash.cut = None;
        assert_eq!(install(r, &some(2)), 1);
        assert!(r.flash.starts() == Some(&some(2)[..]));
        assert_eq!(versions::rescue(&r.flash.data), Some(&some(9)[..]));
        assert!(r.flash.data[RESCUE.end + 0x1000..].iter().all(|b| *b == 0xFF));
    }
    // One version only is whole: neither may be touched to choose
    let mut c = ours();
    c.put(Part::First, 1, &some(1));
    let r = &mut with(c);
    assert!(!r.take(FIRST, 0, &[]) && outcome(r) == Outcome::NotBoth as u8 && r.flash.operations == 0);
}

#[test]
fn back_to_the_disk() {
    let r = &mut with(ours());
    assert!(!r.take(DISK, 0, &[]) && !r.to_disk(100_000));
    let r = &mut with(Chip::blank());
    assert!(!r.to_disk(100_000) && !r.take(DISK, 0, &[1]));
    assert!(r.take(DISK, 60, &[]) && !r.to_disk(59_999) && r.to_disk(60_000));
    assert!(r.take(DISK, 0, &[]) && !r.to_disk(0) && r.to_disk(1000));
}
