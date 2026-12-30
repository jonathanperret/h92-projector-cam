//! Writes files between reads of the card, while sound plays and the microphone listens: three DMA channels at work.
//! `sdk/tests/tests/files.rs` looks at the card afterwards.
#![no_std]
#![no_main]
use h92::card::{Error, Fs};
use h92::microphone::Listening;
use h92::prelude::*;

h92::entry!(main);

/// Copies a file in pieces of changing sizes, to two files in turn, so that their entries in the file tables mix.
fn work(fs: &Fs, m: &mut Listening) -> Result<usize, Error> {
    let mut from = fs.open("in.bin")?;
    let mut to = [fs.create("one.bin")?, fs.create("two.bin")?];
    let mut piece = vec![0; 40_000];
    let (mut heard, mut samples) = (0, [0; 512]);
    for i in 0.. {
        let n = from.read(&mut piece[..[512, 40_000, 777, 4096][i % 4]])?;
        if n == 0 {
            break;
        }
        for file in &mut to {
            file.write(&piece[..n])?;
            // The file tables: single blocks, each read back
            file.flush()?;
        }
        heard += m.read(&mut samples);
    }
    for file in to {
        file.close()?;
    }
    assert!(fs.read("one.bin")? == fs.read("in.bin")?);
    Ok(heard)
}

fn main(mut h: H92) {
    let voice = h.sound.tone(440, 60_000);
    let mut m = h.microphone.listen(16_000).expect("the microphone starts");
    let done = h.card.mount().and_then(|fs| work(&fs, &mut m));
    println!("work: {}", done.is_ok());
    println!("heard: {}", done.is_ok_and(|n| n > 1000));
    println!("sounds: {}", voice.is_playing());
    println!("over");
}
