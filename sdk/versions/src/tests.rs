use crate::chip::*;
use crate::*;
use alloc::vec;

fn read(f: &[u8]) -> Result<Header, Refusal> {
    Header::read(f.first_chunk().unwrap(), f.len() as u64)
}

#[test]
fn checksum() {
    assert_eq!(Crc::of(b"123456789"), 0xCBF4_3926);
}

#[test]
fn files() {
    let good = file(&some(0));
    let h = read(&good).unwrap();
    assert_eq!((h.version(), h.length()), ("0.2.0", some(0).len()));
    let changed = |at: usize, value: u8| {
        let mut f = good.clone();
        f[at] = value;
        f
    };
    for at in 4..HEADER {
        assert_eq!(read(&changed(at, 0x5A)), Err(Refusal::Damaged), "{at}");
    }
    // Something else, another format, another camera
    for (at, value) in [(0, b'X'), (4, 2), (8, b'K')] {
        let mut f = changed(at, value);
        seal(&mut f);
        assert_eq!(read(&f), Err(Refusal::Foreign));
    }
    // Cut short, or longer than it says
    assert_eq!(read(&good[..good.len() - 1]), Err(Refusal::Damaged));
    assert_eq!(read(&[good.clone(), vec![0]].concat()), Err(Refusal::Damaged));
    // Too large for a slot, empty, no whole words
    for length in [SLOT_SIZE - PROGRAM + 4, 0, 6] {
        let mut f = good.clone();
        f[32..36].copy_from_slice(&(length as u32).to_le_bytes());
        seal(&mut f);
        let h = Header::read(f.first_chunk().unwrap(), (HEADER + length) as u64);
        assert_eq!(h, Err(Refusal::Damaged));
    }
}

#[test]
fn the_slot_that_does_not_run() {
    use Part::{First, Second};
    let (a, b) = (some(1), some(2));
    let with = |first: Option<u32>, second: Option<(u32, &[u8])>, running: Option<&[u8]>| {
        let mut c = Chip::blank();
        c.lay_out();
        if let Some(n) = first {
            c.put(First, n, &a);
        }
        if let Some((n, d)) = second {
            c.put(Second, n, d);
        }
        // What changes itself is not compared
        c.running = running.map(|r| r[..SECTOR].to_vec());
        place(&c)
    };
    assert_eq!(with(Some(2), Some((1, &a)), Some(&a)), Some((Second, 3)));
    assert_eq!(with(Some(2), Some((5, &a)), Some(&a)), Some((First, 6)));
    assert_eq!(with(Some(2), None, Some(&a)), Some((Second, 3)));
    assert_eq!(with(Some(2), Some((3, &b)), Some(&b)), Some((First, 4)));
    // The older one runs, by the button: the newer one does not work, and goes
    assert_eq!(with(Some(2), Some((3, &b)), Some(&a)), Some((Second, 4)));
    // Not from the flash, or from another one
    assert_eq!(with(Some(2), Some((3, &b)), None), None);
    assert_eq!(with(Some(2), None, Some(&b)), None);
    assert_eq!(with(None, None, Some(&a)), None);
    assert_eq!(with(Some(u32::MAX), None, Some(&a)), None);
}

#[test]
fn the_slot_for_a_rescue() {
    use Part::{First, Second};
    let with = |numbers: [Option<u32>; 2], damaged: &[Part]| {
        let mut c = Chip::blank();
        c.lay_out();
        for (slot, n) in Part::SLOTS.into_iter().zip(numbers) {
            if let Some(n) = n {
                c.put(slot, n, &some(1));
            }
        }
        for slot in damaged {
            c.data[slot.range().start + PROGRAM + 5] ^= 1;
        }
        place_for_rescue(&c)
    };
    assert_eq!(with([None, None], &[]), Some((First, 1)));
    assert_eq!(with([Some(2), Some(1)], &[]), Some((Second, 3)));
    assert_eq!(with([Some(2), Some(3)], &[]), Some((First, 4)));
    assert_eq!(with([Some(2), Some(1)], &[First]), Some((First, 3)));
    assert_eq!(with([Some(1), Some(2)], &[Second]), Some((Second, 3)));
    assert_eq!(with([Some(1), Some(2)], &[First, Second]), Some((First, 3)));
    assert_eq!(with([Some(2), None], &[]), Some((Second, 3)));
    assert_eq!(place_for_rescue(&Chip::blank()), None);
}

fn write(c: &mut Chip, place: (Part, u32), new: &[u8], h: Header) -> Result<(), Broken> {
    let mut w = Writing::new(place, h);
    let mut rest = new;
    while w.wants() > 0 {
        let (now, then) = rest.split_at(w.wants());
        w.add(c, now)?;
        rest = then;
    }
    w.finish(c)
}

/// The power fails at each moment of the writing: what was whole still starts, and a second try works.
#[test]
fn a_rescue_that_is_cut_short() {
    let (old, new) = (some(1), some(2));
    let header = read(&file(&new)).unwrap();
    for cut in 0.. {
        let mut c = Chip::blank();
        c.lay_out();
        c.put(Part::First, 4, &old);
        c.cut = Some(cut);
        let place = place_for_rescue(&c).unwrap();
        if write(&mut c, place, &new, header).is_ok() {
            assert!(cut > 8 && c.starts() == Some(&new[..]));
            break;
        }
        assert!(c.starts() == Some(&old[..]), "{cut}");
        c.cut = None;
        let place = place_for_rescue(&c).unwrap();
        write(&mut c, place, &new, header).unwrap();
        assert!(c.starts() == Some(&new[..]), "{cut}");
    }
}

#[test]
fn what_is_refused() {
    let new = some(2);
    let header = read(&file(&new)).unwrap();
    let mut c = Chip::blank();
    c.lay_out();
    // Not as much as it wants; too early an end; something else than the header promised
    let mut w = Writing::new((Part::First, 1), header);
    assert_eq!(w.wants(), SECTOR - PROGRAM);
    assert_eq!(w.add(&mut c, &new[..10]), Err(Broken));
    assert_eq!(c.operations, 0);
    w.add(&mut c, &new[..SECTOR - PROGRAM]).unwrap();
    assert_eq!(w.finish(&mut c), Err(Broken));
    assert_eq!(write(&mut c, (Part::First, 1), &some(3), header), Err(Broken));
    assert!(c.starts().is_none());
    // Another flash, as when the program runs from RAM on a camera with the stock firmware
    let mut c = Chip::blank();
    assert_eq!(write(&mut c, (Part::First, 1), &new, header), Err(Broken));
    assert_eq!(c.operations, 0);
}

#[test]
fn the_rescue_program() {
    let mut c = Chip::blank();
    assert_eq!(rescue(&c.data), None);
    let p = some(5);
    c.put_rescue(&p);
    assert_eq!(rescue(&c.data), Some(&p[..]));
    c.data[RESCUE.start + PROGRAM + 9] ^= 1;
    assert_eq!(rescue(&c.data), None);
}

#[test]
fn the_other_one_starts() {
    let (a, b) = (some(1), some(2));
    let both = |numbers: [u32; 2]| {
        let mut c = Chip::blank();
        c.lay_out();
        c.put(Part::First, numbers[0], &a);
        c.put(Part::Second, numbers[1], &b);
        c
    };
    for (numbers, slot, program) in [([1, 2], Part::First, &a), ([7, 2], Part::Second, &b)] {
        for cut in 0.. {
            let mut c = both(numbers);
            let old = c.starts().unwrap().to_vec();
            c.cut = Some(cut);
            if make_first(&mut c, slot).is_ok() {
                assert!(cut == 3 && c.starts() == Some(&program[..]));
                assert!(Part::SLOTS.iter().all(|s| is_whole(&c.data, *s)));
                // Again: nothing to do
                make_first(&mut c, slot).unwrap();
                assert_eq!(c.operations, 3);
                break;
            }
            assert!(c.starts() == Some(&old[..]), "{cut}");
        }
    }
    // The other one is damaged, or missing: that slot may not be touched. Nor the flash of the stock firmware
    let mut c = both([1, 2]);
    c.data[Part::Second.range().start + PROGRAM + 9] ^= 1;
    assert_eq!(make_first(&mut c, Part::First), Err(Broken));
    assert_eq!(make_first(&mut Chip::blank(), Part::First), Err(Broken));
    assert_eq!(c.operations, 0);
}

/// The settings that apps read: the newest whole ones, and only in a flash of ours.
#[test]
fn newest_settings() {
    let sector = |number: u32, text: &[u8]| {
        let mut d = [
            settings::MARK,
            &number.to_le_bytes(),
            &(text.len() as u32).to_le_bytes(),
            text,
        ]
        .concat();
        d.extend(Crc::of(&d).to_le_bytes());
        d
    };
    let mut c = Chip::blank();
    c.lay_out();
    c.put(Part::First, 1, &some(1));
    assert_eq!(settings::newest(&c.data), None);
    let (first, second) = (sector(7, b"volume=3\r\n"), sector(8, b"volume=10\r\n"));
    let at = Part::Settings.range().start;
    c.data[at..][..first.len()].copy_from_slice(&first);
    assert_eq!(settings::newest(&c.data), Some(&b"volume=3\r\n"[..]));
    c.data[at + SECTOR..][..second.len()].copy_from_slice(&second);
    assert_eq!(settings::newest(&c.data), Some(&b"volume=10\r\n"[..]));
    // The newest is damaged: the one before
    c.data[at + SECTOR + settings::TEXT] ^= 1;
    assert_eq!(settings::newest(&c.data), Some(&b"volume=3\r\n"[..]));
    // Another firmware's flash
    c.data[0] ^= 1;
    assert_eq!(settings::newest(&c.data), None);
    assert_eq!(settings::newest(&[]), None);
}
