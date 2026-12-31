//! Images for the flash, made by `../../image.py`: which program starts, from the chip's reset on. Pictures go to
//! `sdk/target/pictures`.
use h92_app_tests::{assert_loud, dump, open_music, song};
use h92emu::machine::{Machine, Stop};
use std::path::PathBuf;
use std::sync::OnceLock;

#[path = "common/flash.rs"]
mod flash;
use flash::{RESCUE, SLOTS, crc32, firmware, image, made, made_as, target};

/// Key codes of the stock firmware
const PROJECTOR: u32 = 2;
const RIGHT: u32 = 8;
/// The BootROM's USB loop (read)
const USB_LOOP: u32 = 0xF000_37A8;
const STAGE: usize = 0x7F_C000;

/// The camera switched on with this flash, the power key held for 1.5 s, and `key` for 1 s.
fn switch_on(flash: Vec<u8>, key: Option<u32>) -> Machine {
    let mut m = Machine::from_reset(dump("bootrom.bin"), flash);
    // Without it the stock firmware does less
    m.bus.per.flash.set_identity(&dump("flash-identity.bin")).unwrap();
    m.bus.per.uart.echo = false;
    m.power_key(true);
    m.hold(key);
    assert_eq!(m.run_for(1.0), Stop::Limit);
    m.hold(None);
    assert_eq!(m.run_for(0.5), Stop::Limit);
    m.power_key(false);
    assert_eq!(m.run_for(4.5), Stop::Limit);
    m
}
#[derive(Debug, PartialEq)]
enum Runs {
    Ours,
    Stock,
}
/// By the first words in the memory, and the picture has something on it.
fn runs(m: &Machine, name: &str) -> Runs {
    std::fs::write(target(&format!("boot-{name}.ppm")), m.bus.screen.ppm()).unwrap();
    assert!(m.bus.screen.rgb().iter().any(|v| *v != 0), "the screen is black");
    let stock = dump("flash.bin");
    let start = &m.bus.sdram[..0x100];
    let first = |elf: PathBuf| {
        let elf = std::fs::read(elf).unwrap();
        h92emu::elf::App::new(&elf).unwrap().segments[0].1[..0x100].to_vec()
    };
    match start {
        s if s == &stock[0x200..0x300] => Runs::Stock,
        s if s == first(firmware()) => Runs::Ours,
        s => panic!("neither runs: {s:02x?}"),
    }
}

/// Puts another program in the second place: the stock firmware, as it can be told apart
fn second(flash: &mut [u8], number: u32) {
    let stock = dump("flash.bin")[0x200..0x200 + 0xB_5400].to_vec();
    let at = SLOTS[1];
    let mut r = b"H92F".to_vec();
    for w in [number, at as u32 + 0x100, stock.len() as u32, crc32(&stock)] {
        r.extend(w.to_le_bytes());
    }
    r.extend(crc32(&r).to_le_bytes());
    flash[at..at + r.len()].copy_from_slice(&r);
    flash[at + 0x100..][..stock.len()].copy_from_slice(&stock);
}

/// While the serial port is on, it holds a data line of the screen on the camera (`soc/uart.md`). From the chip's reset on nobody
/// switches it on, and our firmware switches it off itself, whatever ran before.
#[test]
fn the_serial_port_stays_off() {
    let m = switch_on(image(), None);
    let writes = m.bus.log.entries.iter();
    let writes: Vec<_> = writes
        .filter(|((a, write, ..), _)| *write && *a == 0xC007_0008)
        .collect();
    assert!(writes.iter().all(|(_, e)| e.values == [0]), "{writes:x?}");
    assert!(writes.iter().any(|((_, _, pc, ..), _)| *pc < 0x30_0000), "{writes:x?}");
}

#[test]
fn the_newest_starts() {
    let mut flash = image();
    let m = switch_on(flash.clone(), None);
    assert_eq!((runs(&m, "ours"), m.bus.per.flash.erases), (Runs::Ours, 0));
    // With one program only, the key changes nothing
    let one = made_as("image-one", "image", &["--one"], Some(firmware()));
    assert!(one[SLOTS[1]..RESCUE].iter().all(|b| *b == 0xFF));
    let m = switch_on(one, Some(PROJECTOR));
    assert_eq!(runs(&m, "one-key"), Runs::Ours);
    second(&mut flash, 0);
    assert_eq!(runs(&switch_on(flash.clone(), None), "newest"), Runs::Ours);
    let m = switch_on(flash.clone(), Some(PROJECTOR));
    assert_eq!(runs(&m, "older"), Runs::Stock);
    // Any other key has no effect
    let m = switch_on(flash.clone(), Some(RIGHT));
    assert_eq!(runs(&m, "other-key"), Runs::Ours);
    second(&mut flash, 3);
    assert_eq!(runs(&switch_on(flash, None), "newest-2"), Runs::Stock);
}

#[test]
fn a_damaged_program_is_passed_over() {
    // As installed: the same in the other slot
    let mut flash = image();
    flash[SLOTS[0] + 0x2_0000] ^= 1;
    assert_eq!(runs(&switch_on(flash, None), "first-damaged"), Runs::Ours);
    let mut whole = image();
    second(&mut whole, 3);
    let mut flash = whole.clone();
    flash[SLOTS[1] + 0x2_0000] ^= 1;
    assert_eq!(runs(&switch_on(flash.clone(), None), "damaged"), Runs::Ours);
    // Its record blank, as when the writing was cut short
    flash[SLOTS[1]..SLOTS[1] + 0x1000].fill(0xFF);
    assert_eq!(runs(&switch_on(flash, None), "blank"), Runs::Ours);
    // The older one, asked for by the key
    let mut flash = whole;
    flash[SLOTS[0] + 0x2_0000] ^= 1;
    let m = switch_on(flash, Some(PROJECTOR));
    assert_eq!(runs(&m, "older-damaged"), Runs::Stock);
}

/// Nothing of the stock firmware is left, but for the first day of the clock: the date is still right.
#[test]
fn a_full_replacement() {
    let (flash, stock) = (image(), dump("flash.bin"));
    let parts = stock.chunks(64).zip(0..).filter(|(d, _)| d.iter().any(|b| *b != d[0]));
    let kept = parts.filter(|(d, i)| flash[i * 64..][..64] == **d).count();
    assert_eq!(kept, 0);
    let clock = |flash: Vec<u8>, name: &str| {
        use h92emu::periph::rtc::{counter_seconds, parse_date};
        let mut m = Machine::from_reset(dump("bootrom.bin"), flash);
        m.bus.per.uart.echo = false;
        let date = parse_date("2027-08-09T10:11:12").unwrap();
        m.bus.per.pmu.set_seconds(counter_seconds(date).unwrap());
        m.power_key(true);
        m.run_for(2.0);
        m.power_key(false);
        m.run_for(1.0);
        std::fs::write(target(&format!("boot-{name}.ppm")), m.bus.screen.ppm()).unwrap();
        m.bus.screen.rgb()
    };
    let with = clock(flash.clone(), "date");
    let mut without = flash;
    without[0x1EC..0x1F0].fill(0xFF);
    assert!(with != clock(without, "date-lost"), "the bar shows no time");
}

#[test]
fn nothing_whole_leads_to_usb() {
    let usb = |flash: Vec<u8>| {
        let mut m = Machine::from_reset(dump("bootrom.bin"), flash);
        m.bus.per.uart.echo = false;
        m.power_key(true);
        assert_eq!(m.run(400_000_000, &[USB_LOOP], |_| {}), Stop::Breakpoint(USB_LOOP));
        m.power_key(false);
        m
    };
    let mut flash = image();
    for slot in SLOTS {
        flash[slot + 0x1000] ^= 1;
    }
    let mut m = usb(without_rescue(flash));
    // It stays there without a computer: no watchdog, and no new look at the flash, which would start the first stage again
    const FIRST_STAGE: u32 = 0x30_0000;
    assert_eq!(m.run(2_000_000_000, &[FIRST_STAGE], |_| {}), Stop::Limit);
    // The header lost, as when the installation was cut short
    let mut flash = image();
    flash[..0x1000].fill(0xFF);
    usb(flash);
}

fn flash_rehearsal() -> Vec<u8> {
    static APP: OnceLock<Vec<u8>> = OnceLock::new();
    APP.get_or_init(|| made("rehearse-flash", None)).clone()
}
/// Ours, brought along
fn our_rehearsal() -> Vec<u8> {
    static APP: OnceLock<Vec<u8>> = OnceLock::new();
    APP.get_or_init(|| made("rehearse", Some(firmware()))).clone()
}
/// The first stage from RAM, on a camera whose flash is as the stock firmware's maker left it.
fn rehearse(elf: &[u8]) -> Machine {
    let mut m = switch_on(dump("flash.bin"), None);
    m.take_over(elf).unwrap();
    m.bus.sdram[..0x100].fill(0);
    m.take_sound();
    m.bus.log.entries.clear();
    m
}
/// On, up to the home menu, then through it to the first song of the card, which plays for a second
fn play_music(m: &mut Machine) {
    m.insert_card(&[song()]).unwrap();
    m.power_key(true);
    assert_eq!(m.run_for(1.5), Stop::Limit);
    m.power_key(false);
    assert_eq!(m.run_for(4.5), Stop::Limit);
    open_music(m);
}

/// The stock firmware runs, with its music.
#[test]
fn rehearsal_with_the_flash() {
    let mut m = rehearse(&flash_rehearsal());
    m.power_key(true);
    assert_eq!(m.run_for(1.5), Stop::Limit);
    m.power_key(false);
    assert_eq!(m.run_for(4.5), Stop::Limit);
    assert_eq!(runs(&m, "rehearsal-flash"), Runs::Stock);
    assert_eq!(m.bus.per.flash.erases, 0);

    let mut m = rehearse(&flash_rehearsal());
    play_music(&mut m);
    std::fs::write(target("boot-rehearsal-music.ppm"), m.bus.screen.ppm()).unwrap();
    assert_loud(&mut m);
}

/// The damaged version is passed over, ours starts, with the key held too. The flash is not even read.
#[test]
fn rehearsal() {
    for key in [None, Some(PROJECTOR)] {
        let mut m = rehearse(&our_rehearsal());
        m.bus.per.flash.data.fill(0);
        m.hold(key);
        assert_eq!(m.run_for(1.0), Stop::Limit);
        m.hold(None);
        assert_eq!(m.run_for(3.0), Stop::Limit);
        assert_eq!(runs(&m, "rehearsal"), Runs::Ours);
        assert_eq!(m.bus.per.flash.erases, 0);
    }
}

/// A stock firmware that is not whole does not start.
#[test]
fn rehearsal_with_a_damaged_flash() {
    let elf = flash_rehearsal();
    let mut flash = dump("flash.bin");
    flash[0x200 + 0x8_0000] ^= 1;
    let mut m = Machine::from_reset(dump("bootrom.bin"), flash);
    m.bus.per.uart.echo = false;
    m.power_key(true);
    m.start_app(&elf).unwrap();
    assert_eq!(m.run(400_000_000, &[USB_LOOP], |_| {}), Stop::Breakpoint(USB_LOOP));
}

#[test]
fn the_first_stage_fits() {
    assert!(image()[STAGE + 0x1000..].iter().all(|b| *b == 0xFF));
}

/// What the first stage does, and how long it took, in instructions.
#[derive(Debug, PartialEq)]
enum Goes {
    /// To one of the two versions
    Version,
    Rescue,
    /// To the BootROM's USB mode
    BootRom,
}
fn goes(flash: Vec<u8>, key: Option<u32>, cable: bool, adc: bool) -> (Goes, u64) {
    const CABLE: u32 = 4;
    let rescue = flash[RESCUE + 0x100..][..0x100].to_vec();
    let mut m = Machine::from_reset(dump("bootrom.bin"), flash);
    m.bus.per.uart.echo = false;
    m.bus.per.adc.dead = !adc;
    m.power_key(true);
    m.hold(key);
    if cable {
        m.bus.per.sys.power |= CABLE;
    }
    // Where every program starts
    let to = match m.run(400_000_000, &[USB_LOOP, 0], |_| {}) {
        Stop::Breakpoint(USB_LOOP) => Goes::BootRom,
        Stop::Breakpoint(0) if m.bus.sdram[..0x100] == rescue => Goes::Rescue,
        Stop::Breakpoint(0) => Goes::Version,
        end => panic!("{end:?}"),
    };
    (to, m.cpu.steps)
}
const CHECK_MARK: u32 = 1;
/// One bit of the rescue program is wrong.
fn without_rescue(mut flash: Vec<u8>) -> Vec<u8> {
    flash[RESCUE + 0x1000] ^= 1;
    flash
}

/// From the power-on to the first instruction of the program at address 0, in seconds, and for how long the power key must
/// be held for it to stay on.
fn times(flash: &[u8], key: Option<u32>) -> (f64, f64) {
    let mut m = Machine::from_reset(dump("bootrom.bin"), flash.to_vec());
    m.bus.per.uart.echo = false;
    m.power_key(true);
    m.hold(key);
    m.bus.per.sys.power |= 4;
    assert_eq!(m.run(400_000_000, &[USB_LOOP, 0], |_| {}), Stop::Breakpoint(0));
    let begins = m.cpu.steps as f64 * 2.0 / 144e6;
    let stays = |tenths: u32| {
        let mut m = Machine::from_reset(dump("bootrom.bin"), flash.to_vec());
        m.bus.per.uart.echo = false;
        m.power_key(true);
        m.hold(key);
        assert_eq!(m.run_for(tenths as f64 / 10.0), Stop::Limit);
        m.power_key(false);
        m.run_for(3.0) == Stop::Limit
    };
    let held = (1..30).find(|t| stays(*t)).expect("it always goes off");
    (begins, held as f64 / 10.0)
}

/// The power key need not be held for longer than people do, also when the newer version is damaged and the first stage reads two.
#[test]
fn how_long_a_start_takes() {
    let whole = image();
    let mut damaged = whole.clone();
    second(&mut damaged, 9);
    damaged[SLOTS[1] + 0x5000] ^= 1;
    for (flash, most) in [(whole, 1.0), (damaged, 1.5)] {
        let (begins, held) = times(&flash, None);
        println!("starts after {begins:.2} s, stays on with the key held for {held} s");
        assert!(held <= most);
    }
}

/// The check mark held at the start, with a cable in: the rescue program, whatever the flash holds before it, and the BootROM's
/// USB mode if it is damaged.
#[test]
fn the_check_mark_leads_to_the_repair() {
    let good = image();
    let mut empty = good.clone();
    empty[0x1000..RESCUE].fill(0);
    for flash in [good.clone(), empty] {
        assert_eq!(goes(flash.clone(), Some(CHECK_MARK), true, true).0, Goes::Rescue);
        assert_eq!(
            goes(without_rescue(flash), Some(CHECK_MARK), true, true).0,
            Goes::BootRom
        );
    }
    // Its place blank, or its record damaged
    let mut blank = good.clone();
    blank[RESCUE..STAGE].fill(0xFF);
    assert_eq!(goes(blank, Some(CHECK_MARK), true, true).0, Goes::BootRom);
    let mut other = good.clone();
    other[RESCUE + 12] ^= 4;
    assert_eq!(goes(other, Some(CHECK_MARK), true, true).0, Goes::BootRom);
    // No cable; another key; no key
    assert_eq!(goes(good.clone(), Some(CHECK_MARK), false, true).0, Goes::Version);
    for key in [None, Some(PROJECTOR), Some(RIGHT), Some(7), Some(12)] {
        assert_eq!(goes(good.clone(), key, true, true).0, Goes::Version, "{key:?}");
    }
    // A converter that does not answer costs little time
    let (_, usual) = goes(good.clone(), None, true, true);
    let (to, steps) = goes(good, Some(CHECK_MARK), true, false);
    assert!(to == Goes::Version && steps < usual + 10_000_000, "{usual} {steps}");
}

/// No version is whole: the rescue program, without a key or a cable. It runs as after any start.
#[test]
fn nothing_whole_leads_to_the_repair() {
    let mut flash = image();
    for slot in SLOTS {
        flash[slot + 0x1000] ^= 1;
    }
    assert_eq!(goes(flash.clone(), None, false, true).0, Goes::Rescue);
    let m = switch_on(flash, None);
    let said = String::from_utf8_lossy(&m.bus.per.uart.out).into_owned();
    assert!(said.contains("stand-in: fresh true, home false"), "{said}");
}

/// The first stage from RAM with the check mark held, as for the first trial on a camera: with the rescue program whole, and damaged.
#[test]
fn a_rehearsal_of_the_repair() {
    let damaged = made_as("rehearse-damaged", "rehearse", &["--damaged-rescue"], Some(firmware()));
    for (elf, whole) in [(our_rehearsal(), true), (damaged, false)] {
        let mut m = rehearse(&elf);
        let erases = m.bus.per.flash.erases;
        m.bus.per.uart.out.clear();
        m.hold(Some(CHECK_MARK));
        m.bus.per.sys.power |= 4;
        let end = m.run(600_000_000, &[USB_LOOP], |_| {});
        assert_eq!(end == Stop::Breakpoint(USB_LOOP), !whole);
        let said = String::from_utf8_lossy(&m.bus.per.uart.out).into_owned();
        assert_eq!(said.contains("stand-in: fresh true"), whole, "{said}");
        assert_eq!(m.bus.per.flash.erases, erases);
    }
}

/// With a valid header in the flash: held for a moment or for long, the mode stays, for half a minute after.
#[test]
fn the_usb_mode_stays() {
    const FIRST_STAGE: u32 = 0x30_0000;
    for held in [0.0, 10.0] {
        let mut m = Machine::from_reset(dump("bootrom.bin"), without_rescue(image()));
        m.bus.per.uart.echo = false;
        m.power_key(true);
        m.hold(Some(1));
        m.bus.per.sys.power |= 4;
        assert_eq!(
            m.run(400_000_000, &[FIRST_STAGE], |_| {}),
            Stop::Breakpoint(FIRST_STAGE)
        );
        // Whatever the first stage finds in the internal RAM, the mode works
        m.bus.sram.fill(0xA5);
        assert_eq!(m.run(400_000_000, &[USB_LOOP], |_| {}), Stop::Breakpoint(USB_LOOP));
        m.run_for(held);
        m.hold(None);
        m.power_key(false);
        // A mark where the first stage would be loaded again
        m.bus.sdram[FIRST_STAGE as usize..][..4].fill(0xA5);
        assert_eq!(m.run_for(35.0), Stop::Limit);
        assert_eq!(m.bus.sdram[FIRST_STAGE as usize..][..4], [0xA5; 4]);
        assert!(m.cpu.pc() >= 0xF000_0000, "{:#x}", m.cpu.pc());
        m.plug_in_computer();
        assert_eq!(m.enumerated(5.0).unwrap().id(), (0x1b3f, 0x8006));
    }
}

/// The computer sees the BootROM: after a start from the flash, and in a rehearsal, where the stock firmware had the USB port.
#[test]
fn the_computer_sees_the_bootrom() {
    let mut m = Machine::from_reset(dump("bootrom.bin"), without_rescue(image()));
    m.bus.per.uart.echo = false;
    m.power_key(true);
    m.hold(Some(CHECK_MARK));
    m.plug_in_computer();
    assert_eq!(m.enumerated(5.0).unwrap().id(), (0x1b3f, 0x8006));

    let mut m = h92_app_tests::stock_firmware();
    m.bus.per.uart.echo = false;
    m.insert_card(&[song()]).unwrap();
    m.plug_in_computer();
    m.power_key(true);
    m.run_for(1.5);
    m.power_key(false);
    assert_eq!(m.enumerated(8.0).unwrap().id(), (0x1b3f, 0x8301));
    m.hold(Some(CHECK_MARK));
    let damaged = made_as("rehearse-seen", "rehearse", &["--damaged-rescue"], Some(firmware()));
    m.take_over(&damaged).unwrap();
    let seen = m.usb_until(8.0, |m| {
        m.bus
            .per
            .usb
            .host
            .device
            .as_ref()
            .is_some_and(|d| d.id() == (0x1b3f, 0x8006))
    });
    assert_eq!(seen, Ok(true));
}

/// The check mark held when the cable comes, while our firmware runs: the rescue program, for good.
#[test]
fn the_check_mark_while_it_runs() {
    let mut m = switch_on(image(), None);
    m.bus.per.uart.out.clear();
    m.hold(Some(CHECK_MARK));
    m.run_for(0.3);
    m.bus.per.sys.power |= 4;
    m.run_for(2.0);
    let said = String::from_utf8_lossy(&m.bus.per.uart.out).into_owned();
    assert!(said.contains("stand-in: fresh true, home false"), "{said}");
    assert_eq!(m.bus.per.flash.erases, 0);
}

/// The same with the rescue program damaged: the BootROM, and no device of ours before it.
#[test]
fn the_check_mark_while_it_runs_without_a_rescue() {
    let mut m = switch_on(without_rescue(image()), None);
    m.hold(Some(1));
    m.run_for(0.3);
    m.plug_in_computer();
    assert_eq!(m.enumerated(5.0).unwrap().id(), (0x1b3f, 0x8006));
    std::fs::write(target("boot-repair.ppm"), m.bus.screen.ppm()).unwrap();
    // It stays when the key is let go
    m.hold(None);
    m.run_for(3.0);
    assert_eq!(m.bus.per.usb.host.device.as_ref().unwrap().id(), (0x1b3f, 0x8006));
    assert_eq!(m.bus.per.flash.erases, 0);
}

/// Where our firmware is already, a new image leaves its settings. Of the stock firmware nothing is taken for settings.
#[test]
fn an_image_keeps_our_settings() {
    const SETTINGS: std::ops::Range<usize> = 0x70_0000..0x70_2000;
    let mut flash = image();
    assert!(flash[SETTINGS].iter().all(|b| *b == 0xFF));
    for (i, b) in flash[SETTINGS].iter_mut().enumerate() {
        *b = (i % 251) as u8;
    }
    let file = target("../with-settings.bin");
    std::fs::write(&file, &flash).unwrap();
    let again = made_as(
        "image-again",
        "image",
        &["--flash", file.to_str().unwrap()],
        Some(firmware()),
    );
    assert!(again == flash);
}

/// The step before the installation: the stock firmware as it was, but through the first stage, and the way to the rescue program.
#[test]
fn a_trial_beside_the_stock_firmware() {
    let (flash, stock) = (made("trial", None), dump("flash.bin"));
    for (i, (new, old)) in flash.chunks(0x1000).zip(stock.chunks(0x1000)).enumerate() {
        assert!(new == old || i == 0 || i * 0x1000 >= RESCUE, "sector {i:#x}");
    }
    assert!(flash[0x60..RESCUE] == stock[0x60..RESCUE]);
    for key in [None, Some(PROJECTOR)] {
        let m = switch_on(flash.clone(), key);
        assert_eq!(runs(&m, "trial"), Runs::Stock);
        assert_eq!(m.bus.per.flash.erases, 0);
    }
    assert_eq!(goes(flash.clone(), Some(CHECK_MARK), true, true).0, Goes::Rescue);
    assert_eq!(
        goes(without_rescue(flash.clone()), Some(CHECK_MARK), true, true).0,
        Goes::BootRom
    );
    // Without the converter the stock firmware still starts
    assert_eq!(goes(flash, Some(CHECK_MARK), true, false).0, Goes::Version);
    // Photos taken without a card reach the place of the rescue program at last
    let mut full = stock;
    full[0x7E_0000] = 0;
    let file = target("../full.bin");
    std::fs::write(&file, full).unwrap();
    let out = target("../trial-refused.bin");
    let why = flash::tool(&["trial", "--flash", file.to_str().unwrap(), out.to_str().unwrap()]);
    assert!(why.unwrap_err().contains("not blank"));
}

/// Our firmware in the flash with these settings, the camera switched off at this time, and nobody at the power key.
fn asleep(settings: &str, time: &str) -> Machine {
    let mut flash = image();
    let mut d = b"H92S\x01\0\0\0".to_vec();
    d.extend((settings.len() as u32).to_le_bytes());
    d.extend(settings.as_bytes());
    d.extend(crc32(&d).to_le_bytes());
    flash[0x70_0000..][..d.len()].copy_from_slice(&d);
    let mut m = Machine::from_reset(dump("bootrom.bin"), flash);
    m.bus.per.uart.echo = false;
    set_time(&mut m, time);
    m.power_key(false);
    m
}
/// On a Friday
fn set_time(m: &mut Machine, time: &str) {
    use h92emu::periph::rtc::{counter_seconds, parse_date};
    let date = parse_date(&format!("2027-01-01 {time}")).unwrap();
    m.bus.per.pmu.set_seconds(counter_seconds(date).unwrap());
}
fn shot(m: &Machine, name: &str) -> Vec<u8> {
    std::fs::write(target(&format!("alarm-{name}.ppm")), m.bus.screen.ppm()).unwrap();
    m.bus.screen.rgb()
}
fn press(m: &mut Machine, keys: &[u32]) {
    for key in keys {
        m.hold(Some(*key));
        m.run_for(0.08);
        m.hold(None);
        m.run_for(0.12);
    }
}
/// From the home menu to the alarm clock, with a picture of each state of its page
fn alarm_page(m: &mut Machine, name: &str) {
    const LEFT: u32 = 7;
    shot(m, &format!("home-{name}"));
    press(m, &[LEFT, LEFT, LEFT, CHECK_MARK, RIGHT, RIGHT, RIGHT, CHECK_MARK]);
    shot(m, &format!("on-{name}"));
    press(m, &[CHECK_MARK, RIGHT, RIGHT, RIGHT, CHECK_MARK]);
    shot(m, &format!("off-{name}"));
}

/// Off on the battery: the alarm switches the camera on, which rings; at any other time it goes off again.
#[test]
fn the_alarm_switches_the_camera_on() {
    use h92emu::periph::pins::BACKLIGHT;
    let mut m = asleep("volume=0\r\nalarm=on 07:00 1234567\r\n", "06:58:00");
    assert_eq!(m.run_for(3.0), Stop::Off);
    assert!(m.bus.per.pmu.sleep(200.0));
    m.restart();
    m.take_sound();
    assert_eq!(m.run_for(2.0), Stop::Limit);
    assert!(m.bus.per.drives(BACKLIGHT));
    shot(&m, "rings-en");
    assert!(m.take_sound().iter().any(|s| s.unsigned_abs() > 2000), "it rings");
    // The next day's is armed: a start by a cable, say, does not make it ring again
    let mut again = asleep("alarm=on 07:00 1234567\r\n", "07:01:00");
    again.bus.per.pmu.regs = m.bus.per.pmu.regs;
    assert_eq!(again.run_for(3.0), Stop::Off);
    // After a key the camera stays on
    press(&mut m, &[RIGHT]);
    alarm_page(&mut m, "en");
    assert!(!m.bus.per.pmu.sleep(1.0));
}

/// Off with a cable in, where the chip keeps its supply: it rings too, without a new start.
#[test]
fn the_alarm_rings_on_the_charger() {
    use h92emu::periph::pins::BACKLIGHT;
    const CABLE: u32 = 4;
    let mut m = asleep("language=fr\r\nalarm=on 07:00 12345\r\n", "06:00:00");
    m.bus.per.sys.power |= CABLE;
    assert_eq!(m.run_for(1.0), Stop::Limit);
    assert!(!m.bus.per.drives(BACKLIGHT) && m.bus.per.sys.given_up());
    m.take_sound();
    set_time(&mut m, "06:59:59");
    assert_eq!(m.run_for(2.5), Stop::Limit);
    assert!(m.bus.per.drives(BACKLIGHT) && !m.bus.per.sys.given_up());
    shot(&m, "rings-fr");
    assert!(m.take_sound().iter().any(|s| s.unsigned_abs() > 2000), "it rings");
    press(&mut m, &[RIGHT]);
    alarm_page(&mut m, "fr");
}
