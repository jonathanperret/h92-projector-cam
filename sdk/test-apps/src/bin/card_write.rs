//! What the card's driver writes, read back: **only for a spare card with nothing on it.** It writes to the last 2 MiB of the
//! card, whatever is there, and to files in the folder CARDTEST, which the card must have, empty, or it does nothing.
//! Then `fsck_msdos -n` on the computer. At the end it goes back to the disk by itself.
#![no_std]
#![no_main]
use h92::card::{Error, BLOCK};
use h92::prelude::*;

h92::entry!(main);
h92::about!("Card write test");

const FOLDER: &str = "CARDTEST";
/// Blocks at the end of the card that are written
const PLACE: u32 = 4096;
const FILE: usize = 32 * 1024;

/// Interrupts that take a while, as an app with sound has them.
fn interrupt() {
    sleep(Micros(20));
}

/// Each word says which it is.
fn word(pass: u32, block: u32, i: usize) -> u32 {
    pass << 28 | (block & 0xF_FFFF) << 8 | i as u32 | 0x80
}
fn pattern(pass: u32, block: u32, to: &mut [u8]) {
    for (n, b) in to.as_chunks_mut::<BLOCK>().0.iter_mut().enumerate() {
        for (i, w) in b.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            *w = word(pass, block + n as u32, i).to_le_bytes();
        }
    }
}

/// Prints the first wrong words with those expected; how many blocks are wrong.
fn compare(what: &str, wanted: &[u8], got: &[u8]) -> u32 {
    let mut wrong = 0;
    for (n, (w, g)) in wanted.chunks(BLOCK).zip(got.chunks(BLOCK)).enumerate() {
        if w == g {
            continue;
        }
        wrong += 1;
        if wrong > 3 {
            continue;
        }
        let words = |b: &[u8], from: usize| -> Vec<String> {
            let words = b.as_chunks::<4>().0;
            words[from..(from + 10).min(words.len())]
                .iter()
                .map(|w| format!("{:08x}", u32::from_le_bytes(*w)))
                .collect()
        };
        let first = w.chunks(4).zip(g.chunks(4)).position(|(a, b)| a != b).unwrap_or(0);
        println!("{what}, block {n}, from word {first}");
        println!("  wrote {}", words(w, first).join(" "));
        println!("  read  {}", words(g, first).join(" "));
    }
    wrong
}

/// `times` writes of `count` blocks, each after a read and after a write in turn.
fn blocks(h: &mut H92, pass: u32, count: usize, times: u32) -> u32 {
    let end = h.card.start().map_or(0, |c| c.blocks);
    let (mut out, mut back) = (vec![0u8; count * BLOCK], vec![0u8; count * BLOCK]);
    let (mut wrong, mut errors) = (0, 0);
    let place = |n: u32| end - PLACE + n * count as u32 % PLACE;
    for n in 0..times {
        pattern(pass, place(n), &mut out);
        errors += h.card.write_blocks(place(n), &out).is_err() as u32;
        if n % 2 == 0 {
            errors += h.card.read_blocks(place(n), &mut back).is_err() as u32;
            wrong += compare("raw", &out, &back);
        }
    }
    for n in 0..times {
        pattern(pass, place(n), &mut out);
        errors += h.card.read_blocks(place(n), &mut back).is_err() as u32;
        wrong += compare("raw, later", &out, &back);
    }
    println!("pass {pass}: {times} writes of {count} blocks: {wrong} blocks wrong, {errors} errors");
    wrong + errors
}

fn files(h: &mut H92, pass: u32) -> Result<u32, Error> {
    let fs = h.card.mount()?;
    let (mut data, mut wrong) = (vec![0u8; FILE], 0);
    for n in 0..20u32 {
        // Ten files, each written twice
        let name = format!("{FOLDER}/a long name {pass} {}.sav", n % 10);
        pattern(pass, n * 64, &mut data);
        fs.write(&name, &data)?;
        wrong += compare(&name, &data, &fs.read(&name)?);
    }
    println!("pass {pass}: 20 files: {wrong} blocks wrong");
    Ok(wrong)
}

/// Whether the card has the folder, and no file of any size.
fn is_spare(h: &mut H92) -> Result<bool, Error> {
    let fs = h.card.mount()?;
    let mut marked = false;
    for entry in fs.list("")?.iter().filter(|e| !e.name.starts_with('.')) {
        if !entry.is_folder {
            println!("the card has a file: {}", entry.name);
            return Ok(false);
        }
        marked |= entry.name == FOLDER;
        if fs
            .list(&entry.name)?
            .iter()
            .any(|e| !e.name.starts_with('.') && (e.is_folder || e.size > 0))
        {
            println!("the folder {} is not empty", entry.name);
            return Ok(false);
        }
    }
    Ok(marked)
}

fn main(h: H92) {
    test(h);
    // For the computer to read the last lines
    sleep(Micros(5_000_000));
    h92::usb::restart_to_loader()
}

fn test(mut h: H92) {
    match is_spare(&mut h) {
        Ok(true) => {}
        other => return println!("not a spare card with an empty folder {FOLDER}: {other:?}. Nothing written. end"),
    }
    println!("{:?}", h.card.start());
    let mut bad = 0;
    for pass in 0..2 {
        if pass == 1 {
            println!("with interrupts: {}", h.timers[0].at_hz(8000, interrupt).is_ok());
        }
        for (count, times) in [(1, 1000), (2, 200), (8, 100), (64, 30), (1024, 4)] {
            bad += blocks(&mut h, pass, count, times);
        }
        match files(&mut h, pass) {
            Ok(wrong) => bad += wrong,
            Err(e) => {
                println!("files: {e}");
                bad += 1;
            }
        }
    }
    h.timers[0].stop();
    println!("{bad} faults. end");
}
