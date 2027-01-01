//! The card without a file system: block 1000 on is copied, one block added to each byte, to block 5000 on.
//! `sdk/tests/tests/card.rs` made the card, and looks at it afterwards.
#![no_std]
#![no_main]
use h92::card::{BlockError, BLOCK};
use h92::prelude::*;

h92::entry!(main);

fn copy(h: &mut H92, from: u32, to: u32, count: usize, offset: usize) -> Result<(), BlockError> {
    let mut buffer = vec![0u8; count * BLOCK + 4];
    let part = &mut buffer[offset..offset + count * BLOCK];
    h.card.read_blocks(from, part)?;
    part.iter_mut().for_each(|b| *b = b.wrapping_add(1));
    h.card.write_blocks(to, part)
}

fn main(mut h: H92) {
    println!("before start: {:?}", h.card.read_blocks(0, &mut [0; BLOCK]));
    println!("{:?}", h.card.start());
    println!("{:?}", h.card.start().map(|c| c.blocks));
    let mut at = 0;
    // One block, several, more than one command takes; then the same from addresses that DMA cannot use
    for (count, offset) in [(1, 0), (7, 0), (1300, 0), (1, 1), (19, 2)] {
        println!(
            "{count} {offset} {:?}",
            copy(&mut h, 1000 + at, 5000 + at, count, offset)
        );
        at += count as u32;
    }
    let end = h.card.start().map_or(0, |c| c.blocks);
    println!("last {:?}", h.card.read_blocks(end - 1, &mut [0; BLOCK]));
    println!("beyond {:?}", h.card.read_blocks(end, &mut [0; BLOCK]));
    println!("ready to lose the card");
    loop {
        if let Err(e) = h.card.read_blocks(0, &mut [0; BLOCK]) {
            println!("lost: {e:?}, then {:?}", h.card.start());
            break;
        }
    }
    println!("end");
    loop {
        h.buttons.poll();
    }
}
