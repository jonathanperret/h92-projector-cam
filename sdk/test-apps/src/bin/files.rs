//! Files and folders of the card. `sdk/tests/tests/files.rs` made the card, and looks at it afterwards.
#![no_std]
#![no_main]
use core::fmt::Write;
use h92::card::{Error, Fs, Mode};
use h92::prelude::*;

h92::entry!(main);

fn work(fs: &Fs) -> Result<(), Error> {
    let mut names: Vec<String> = fs.list("")?.iter().map(|e| format!("{}={}", e.name, e.size)).collect();
    names.sort();
    println!("root: {}", names.join("|"));
    println!("text: {}", fs.read_to_string("/Folder/A long name, with é.txt")?);
    println!("nothing: {:?}", fs.read("Folder/not here"));

    // Large: whole, then in pieces of odd sizes from the middle
    let big = fs.read("folder/BIG.BIN")?;
    let mut file = fs.open("Folder/big.bin")?;
    file.seek(700_001)?;
    let mut at = 700_001;
    let mut piece = vec![0; 70_003];
    while let n @ 1.. = file.read(&mut piece)? {
        assert!(piece[..n] == big[at..at + n]);
        at += n;
    }
    assert_eq!((at, file.position()), (big.len(), file.size()));

    fs.create_folder("New folder with a long name")?;
    println!("again: {:?}", fs.create_folder("New folder with a long name"));
    fs.write("New folder with a long name/copy of big.bin", &big)?;
    fs.write("New folder with a long name/short.txt", b"one")?;
    fs.append("New folder with a long name/short.txt", b", two")?;
    let mut log = fs.create("New folder with a long name/log.txt")?;
    for i in 0..2000 {
        writeln!(log, "line {i}").map_err(|_| Error::Full)?;
    }
    log.flush()?;
    println!("flushed");
    log.close()?;
    let mut edit = fs.open_with("Folder/edit.bin", Mode::Edit)?;
    edit.seek(1000)?;
    edit.write(b"changed")?;
    println!("in use: {:?}", fs.read("Folder/edit.bin"));
    drop(edit);
    fs.delete("Folder/old.txt")?;
    println!("not empty: {:?}", fs.delete("Folder"));
    fs.rename("Folder/moved.txt", "New folder with a long name/Moved here.txt")?;
    println!("exists: {} {}", fs.exists("folder/old.txt"), fs.exists("FOLDER"));
    Ok(())
}

fn main(mut h: H92) {
    match h.card.mount() {
        Ok(fs) => println!("work: {:?}", work(&fs)),
        Err(e) => println!("mount: {e}"),
    }
    let fs = h.card.mount();
    println!("take it out");
    while h.card.is_present() {}
    println!("gone: {:?}", fs.map(|fs| fs.read("folder/big.bin").map(|d| d.len())));
    println!("without: {:?}", h.card.mount().map(|_| ()));
    println!("put another in");
    let fs = loop {
        match h.card.mount() {
            Ok(fs) => break fs,
            Err(Error::NoCard) => {}
            Err(e) => {
                println!("end: {e}");
                return;
            }
        }
    };
    println!("other card: {:?}", fs.read_to_string("OTHER.TXT"));
    println!("end");
    loop {
        h.buttons.poll();
    }
}
