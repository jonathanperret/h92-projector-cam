//! Files and folders: an app works on a card, the crate `fatfs` and the computer's own tool look at the result.
use fatfs::FatType;
use h92_app_tests::{Camera, SECOND, built, empty_card, files, fill, noise, read};
use h92emu::periph::sdc::Card;

/// A write to the card right after a read failed when the DMA channel was still set for the read.
#[test]
fn written_between_reads_beside_sound_and_microphone() {
    let elf = std::fs::read(built("test-apps", "--bin", "card_beside_sound")).unwrap();
    let whole = noise(300_001, 4);
    let mut card = empty_card(40, FatType::Fat32);
    fill(&mut card, &[("in.bin", &whole)]);
    let mut c = Camera::with_app(Some(card), &elf);
    let said = c.until_said(60 * SECOND, "over");
    for line in ["work: true", "heard: true", "sounds: true"] {
        assert!(said.contains(line), "{said}");
    }
    let mut card = c.card().to_vec();
    let size = c.m.bus.per.sdc.card.as_ref().unwrap().size;
    card.resize(size, 0);
    // Both file tables: where the first one starts and how long each is, from the volume's first block
    let word = |at: usize, n: usize| card[at..at + n].iter().rev().fold(0, |v, b| v << 8 | *b as usize);
    let volume = word(454, 4) * 512;
    let (first, length) = (volume + word(volume + 14, 2) * 512, word(volume + 36, 4) * 512);
    let tables = &card[first..first + 2 * length];
    // An entry of 4 bytes for each block of the three files
    assert!(tables[..length].iter().filter(|b| **b != 0).count() > 3 * whole.len() / 512);
    assert!(tables[..length] == tables[length..], "the two file tables differ");
    let on_it = files(&mut card);
    for name in ["in.bin", "one.bin", "two.bin"] {
        assert!(read(&on_it, name) == whole, "{name}");
    }
}

fn files_app(mut card: Vec<u8>, name: &str) {
    let elf = std::fs::read(built("test-apps", "--bin", "files")).unwrap();
    let (big, edited) = (noise(1_500_003, 2), noise(3000, 3));
    fill(
        &mut card,
        &[
            ("Folder/A long name, with é.txt", "contents, with é".as_bytes()),
            ("Folder/big.bin", &big),
            ("Folder/edit.bin", &edited),
            ("Folder/old.txt", b"old"),
            ("Folder/moved.txt", b"moved"),
            ("At the root.txt", b"12345"),
        ],
    );
    // The crate that made the folder has its own ways
    let before = complaints(&card, name);
    let mut c = Camera::with_app(Some(card), &elf);
    let said = c.until_said(60 * SECOND, "take it out");
    println!("{said}");
    for line in [
        "root: At the root.txt=5|Folder=0\n",
        "text: contents, with é\n",
        "nothing: Err(NotFound)",
        "again: Err(Exists)",
        "in use: Err(InUse)",
        "not empty: Err(Denied)",
        "exists: false true",
        "work: Ok(())",
    ] {
        assert!(said.contains(line), "{line}");
    }
    let mut card = c.card().to_vec();
    let size = c.m.bus.per.sdc.card.as_ref().unwrap().size;
    card.resize(size, 0);
    assert_eq!(complaints(&card, name), before);
    let on_it = files(&mut card);
    let new = |name: &str| read(&on_it, &format!("New folder with a long name/{name}"));
    assert!(new("copy of big.bin") == big && read(&on_it, "Folder/big.bin") == big);
    assert_eq!(new("short.txt"), b"one, two");
    assert_eq!(new("Moved here.txt"), b"moved");
    let log: String = (0..2000).map(|i| format!("line {i}\n")).collect();
    assert_eq!(new("log.txt"), log.as_bytes());
    let mut expected = edited;
    expected[1000..1007].copy_from_slice(b"changed");
    assert!(read(&on_it, "Folder/edit.bin") == expected);
    let names: Vec<String> = on_it
        .root_dir()
        .open_dir("Folder")
        .unwrap()
        .iter()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, [".", "..", "A long name, with é.txt", "big.bin", "edit.bin"]);

    c.m.bus.per.sdc.card = None;
    let said = c.until_said(20 * SECOND, "put another in");
    assert!(said.contains("gone: Ok(Err(NoCard))\nwithout: Err(NoCard)"), "{said}");
    let mut other = empty_card(8, FatType::Fat16);
    fill(&mut other, &[("OTHER.TXT", b"hello")]);
    c.m.bus.per.sdc.card = Some(Card::new(other));
    let said = c.until_said(20 * SECOND, "end");
    assert!(said.contains(r#"other card: Ok("hello")"#), "{said}");
}

/// What the system's own checker finds wrong, where there is one (macOS).
fn complaints(card: &[u8], name: &str) -> Vec<String> {
    let tool = "/sbin/fsck_msdos";
    if !std::path::Path::new(tool).exists() {
        return vec![];
    }
    let file = std::env::temp_dir().join(format!("sdk-tests-{}-{name}", std::process::id()));
    std::fs::write(&file, &card[2048 * 512..]).unwrap();
    let out = std::process::Command::new(tool).arg("-n").arg(&file).output().unwrap();
    std::fs::remove_file(&file).unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("Phase 3"), "{text}");
    // Not the phases and the answers, nor the numbers of files and free clusters
    let kept =
        |l: &&str| !l.starts_with("**") && !l.ends_with("? no") && !l.contains(" files, ") && !l.contains("FSInfo");
    text.lines()
        .filter(kept)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

#[test]
fn fat16() {
    files_app(empty_card(100, FatType::Fat16), "fat16");
}
#[test]
fn fat32() {
    files_app(empty_card(40, FatType::Fat32), "fat32");
}
/// A card put in at any moment of the search for one is found, and counts in blocks as it must.
#[test]
fn put_in_at_any_moment() {
    let elf = std::fs::read(built("test-apps", "--bin", "files")).unwrap();
    let mut card = empty_card(8, FatType::Fat16);
    fill(&mut card, &[("OTHER.TXT", b"hello")]);
    for moment in 0..20 {
        // The search takes about 2 ms, 144000 instructions
        let mut c = Camera::with_app(None, &elf);
        c.until_said(20 * SECOND, "put another in");
        c.m.run(moment * 10_007, &[], |_| {});
        c.m.bus.per.sdc.card = Some(Card::new(card.clone()));
        let said = c.until_said(20 * SECOND, "end");
        assert!(said.contains(r#"other card: Ok("hello")"#), "{moment}: {said}");
    }
}
/// The card image of the emulator, 2 GiB of FAT16 in clusters of 32 KiB
#[test]
fn emulators_card() {
    let card = h92emu::cardimage::with_files(&[]).unwrap();
    let elf = std::fs::read(built("test-apps", "--bin", "files")).unwrap();
    let mut c = Camera::with_app(Some(card), &elf);
    let said = c.until_said(20 * SECOND, "take it out");
    assert!(said.contains("root: \nwork: Err(NotFound)"), "{said}");
}
