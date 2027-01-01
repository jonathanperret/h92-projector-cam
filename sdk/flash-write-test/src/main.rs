//! Tries the writing of the flash on one sector near its end, and only if that sector is blank. **It writes nothing
//! until OK is pressed**, and leaves the sector blank.
#![no_std]
#![no_main]
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::text::Text;
use h92::embedded_graphics;
use h92::flash::{Error, Writer, PAGE, SECTOR, SIZE};
use h92::prelude::*;

h92::entry!(main);
h92::about!("Flash write test");

/// Nothing uses it: `docs/notes/firmware.md`
const PLACE: usize = 0x7F_C000;

fn say(h: &mut H92, text: &str) {
    println!("{text}");
    h.screen.clear(Rgb565::BLACK).ok();
    let style = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    Text::new(text, Point::new(10, 30), style).draw(&mut h.screen).ok();
    h.screen.show().ok();
}

/// Of the whole flash but the sector, to see that nothing else changes.
fn sum(d: &[u8]) -> u32 {
    let words = d.as_chunks::<4>().0.iter().enumerate();
    let others = words.filter(|(i, _)| !(PLACE / 4..(PLACE + SECTOR) / 4).contains(i));
    others.fold(0, |s, (_, w)| s.rotate_left(5).wrapping_add(u32::from_le_bytes(*w)))
}

fn expect<T: PartialEq + core::fmt::Debug>(what: &str, found: T, expected: T) -> bool {
    let good = found == expected;
    match good {
        true => println!("{what}: good"),
        false => println!("{what}: BAD, {found:x?} instead of {expected:x?}"),
    }
    good
}

fn refusals(w: &mut Writer) -> bool {
    let before = Err(Error::OutOfRange);
    expect("erase before", w.erase(PLACE - SECTOR), before)
        & expect("erase after", w.erase(PLACE + SECTOR), before)
        & expect("erase within a sector", w.erase(PLACE + PAGE), before)
        & expect("program before", w.program(PLACE - 1, &[0; 2]), before)
        & expect("program across the end", w.program(PLACE + SECTOR - 1, &[0; 2]), before)
        & expect("replace across the end", w.replace(PLACE + SECTOR - 1, &[0; 2]), before)
        & expect("a place beyond all", w.program(usize::MAX, &[0; 2]), before)
}

fn work(w: &mut Writer) -> Result<bool, Error> {
    let start = Instant::now();
    w.erase(PLACE)?;
    println!("erase: {} us", start.elapsed().0);
    let data: Vec<u8> = (0..2 * PAGE + 20).map(|i| (i * 7 + i / 256) as u8).collect();
    let mut good = true;
    // Across two edges of pages, neither end at one
    let start = Instant::now();
    w.program(PLACE + PAGE - 10, &data)?;
    println!("3 pages and their edges: {} us", start.elapsed().0);
    good &= expect(
        "contents",
        w.contents()[PLACE + PAGE - 10..][..data.len()] == data[..],
        true,
    );
    good &= expect("blank before", w.is_blank(PLACE..PLACE + PAGE - 10)?, true);
    good &= expect("blank after", w.is_blank(PLACE + 3 * PAGE + 10..PLACE + SECTOR)?, true);
    // The very ends, one byte each
    w.program(PLACE, &[0x5A])?;
    w.program(PLACE + SECTOR - 1, &[0xA5])?;
    good &= expect(
        "ends",
        (w.contents()[PLACE], w.contents()[PLACE + SECTOR - 1]),
        (0x5A, 0xA5),
    );
    good &= expect("not blank", w.program(PLACE, &[0xFF]), Err(Error::NotBlank(PLACE)));
    // From the flash itself; then over it, with an erase
    let copy = w.contents()[PLACE + PAGE..][..PAGE].to_vec();
    w.program(PLACE + 8 * PAGE, &copy)?;
    w.replace(PLACE + PAGE, &[0xEE; 3])?;
    let d = &w.contents()[PLACE..][..SECTOR];
    let kept = d[PAGE + 3..2 * PAGE] == copy[3..] && d[8 * PAGE..9 * PAGE] == copy[..] && d[SECTOR - 1] == 0xA5;
    good &= expect("replaced", (d[PAGE..PAGE + 3] == [0xEE; 3], kept), (true, true));
    Ok(good)
}

fn main(mut h: H92) {
    say(
        &mut h,
        "This erases and writes\n4 KiB of the flash,\nat 0x7FC000.\n\nOK: do it\nany other button: leave",
    );
    h.buttons.wait_released();
    if h.buttons.wait() != Button::Ok {
        say(&mut h, "Nothing was written.");
        return;
    }
    say(&mut h, "Working...");
    expect(
        "not whole sectors",
        h.flash.writer(PLACE..PLACE + 1).err(),
        Some(Error::OutOfRange),
    );
    expect(
        "beyond the chip",
        h.flash.writer(PLACE..SIZE + SECTOR).err(),
        Some(Error::OutOfRange),
    );
    let before = sum(h.flash.contents());
    let result = match h.flash.writer(PLACE..PLACE + SECTOR) {
        Err(e) => format!("Refused: {e}"),
        Ok(w) if w.is_blank(PLACE..PLACE + SECTOR) != Ok(true) => "The sector is in use.\nNothing was written.".into(),
        Ok(mut w) => {
            let refused = refusals(&mut w);
            let worked = work(&mut w);
            let blank = w.erase(PLACE);
            match (refused, worked, blank) {
                (true, Ok(true), Ok(())) => "All good.".into(),
                (_, Err(e), Ok(())) => format!("Failed: {e}\nThe sector is blank."),
                (_, Err(e), Err(_)) => format!("Failed: {e}\nTHE SECTOR IS NOT BLANK."),
                (_, _, Err(e)) => format!("Not blank again: {e}"),
                _ => "Something is BAD:\nsee the serial port.".into(),
            }
        }
    };
    let same = expect("the rest of the flash", sum(h.flash.contents()), before);
    let result = result.replace("0x", "\n0x");
    say(
        &mut h,
        &format!(
            "{result}\nThe rest is {}.\n\nPress a button.",
            if same { "unchanged" } else { "CHANGED" }
        ),
    );
    h.buttons.wait_released();
    h.buttons.wait();
}
