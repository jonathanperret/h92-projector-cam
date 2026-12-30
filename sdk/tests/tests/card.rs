//! The card's driver, against the emulator's card.
use sdk_tests::{build, Camera, SECOND};

fn pattern(blocks: usize) -> Vec<u8> {
    let mut x = 1u32;
    let mut next = || {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (x >> 24) as u8
    };
    (0..blocks * 512).map(|_| next()).collect()
}

fn blocks_app(stock: u64) {
    const COPIED: usize = 1 + 7 + 1300 + 1 + 19;
    let elf = std::fs::read(build("test-apps", "--bin", "blocks")).unwrap();
    let mut card = pattern(8000);
    // Nothing that the stock firmware could mount
    card[..512].fill(0);
    let mut c = Camera::stock(Some(card.clone()), stock);
    let before = c.card().to_vec();
    c.start(&elf);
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
    blocks_app(0);
}
#[test]
fn blocks_after_the_stock_firmware() {
    blocks_app(330_000_000);
}
