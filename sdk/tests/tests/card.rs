//! The card's driver, against the emulator's card.
use h92_app_tests::{Camera, SECOND, built, noise};

fn blocks_app(start: fn(Option<Vec<u8>>, &[u8]) -> Camera) {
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
