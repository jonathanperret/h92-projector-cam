//! The card's driver, against the emulator's card.
use fatfs::FatType;
use h92_app_tests::{Camera, SECOND, built, empty_card, files, fill, noise};

fn blocks_app(start: impl Fn(Option<Vec<u8>>, &[u8]) -> Camera) {
    const COPIED: usize = 1 + 7 + 1300 + 1 + 19;
    let elf = std::fs::read(built("test-apps", "--bin", "blocks")).unwrap();
    let mut card = noise(8000 * 512, 1);
    // Nothing that the stock firmware could mount
    card[..512].fill(0);
    let mut c = start(Some(card), &elf);
    let before = c.card().to_vec();
    let said = c.until_said(5 * SECOND, "ready to lose the card");
    println!("{said}");
    assert!(said.contains("before start: Err(NoCard)"));
    assert!(!said.contains("0 Err") && said.matches("Ok(())").count() == 6, "{said}");
    assert!(said.contains("beyond Err(OutOfRange)"));
    let now = c.card();
    let part = |d: &[u8], block: usize| d[block * 512..(block + COPIED) * 512].to_vec();
    let expected: Vec<u8> = part(&before, 1000).iter().map(|b| b.wrapping_add(1)).collect();
    assert!(part(now, 5000) == expected);
    assert!(now[..5000 * 512] == before[..5000 * 512], "written elsewhere");
    assert!(now[(5000 + COPIED) * 512..] == before[(5000 + COPIED) * 512..]);

    assert_eq!(c.m.bus.per.sdc.spoilt, 0);

    c.m.bus.per.sdc.card = None;
    let said = c.until_said(20 * SECOND, "end");
    assert!(said.contains("lost: Gone, then Err(NoCard)"), "{said}");
    assert!(c.m.bus.per.sdc.unknown.is_empty());
}

#[test]
fn blocks_from_power_on() {
    blocks_app(Camera::with_app);
}
#[test]
fn blocks_after_the_stock_firmware() {
    blocks_app(Camera::taken_over);
}
/// The end of a block takes its time, and the card is busy after it: nothing may come before.
#[test]
fn blocks_that_take_time() {
    blocks_app(|card, elf| {
        let mut c = Camera::with_app(card, elf);
        // The last two words, the check code with its end and the card's answer are 89 clocks; more than that, as the
        // emulator's processor is not as fast as the camera's to the cycle
        c.m.bus.per.sdc.block_end = 200;
        c.m.bus.per.sdc.programming = 144_000;
        c
    });
}
/// The test for the camera with a spare card: it writes only with an empty folder CARDTEST and no file.
#[test]
fn write_test() {
    let elf = std::fs::read(built("test-apps", "--bin", "card_write")).unwrap();
    let mut spare = empty_card(40, FatType::Fat32);
    files(&mut spare).root_dir().create_dir("CARDTEST").unwrap();
    let mut c = Camera::with_app(Some(spare.clone()), &elf);
    let said = c.until_said(200 * SECOND, "end");
    println!("{said}");
    assert!(said.contains("\n0 faults. end"));

    fill(&mut spare, &[("PHOTO/one.jpg", b"kept")]);
    for card in [spare, empty_card(40, FatType::Fat32)] {
        let mut c = Camera::with_app(Some(card.clone()), &elf);
        assert!(c.until_said(20 * SECOND, "end").contains("Nothing written"));
        assert!(c.card() == card);
    }
}
