//! Boot from the dumps in ../dumps. The addresses are those of this firmware; see README.md for what they are.
use h92emu::image;
use h92emu::machine::{Machine, Stop};
use h92emu::periph::adc::BUTTONS;
use h92emu::periph::{pins, sdc::Card, CYCLES_PER_INSTRUCTION};
use h92emu::{cardimage, debug};

const IDLE: u32 = 0xb80;

fn dumps() -> (Vec<u8>, Vec<u8>) {
    let d = image::dumps_dir();
    (
        image::load(&d.join("bootrom.bin")).unwrap(),
        image::load(&d.join("flash.bin")).unwrap(),
    )
}

/// Runs until the stock firmware prints `text`; gives everything it printed.
fn runs_to(m: &mut Machine, text: &str, limit: u64) -> String {
    let mut out = String::new();
    while !out.contains(text) {
        let stop = m.run(1_000_000, &[], |m| {
            if let Some(t) = debug::debug_print(m) {
                out += &t;
            }
        });
        assert_eq!(stop, Stop::Limit, "{out}");
        assert!(m.cpu.steps < limit, "no {text:?} in:\n{out}");
    }
    println!("{text:?} by instruction {}", m.cpu.steps);
    out
}

/// A card, and the numbers of the camera's flash chip: without them the stock firmware drops one sound in four, at
/// random (0x65B0C), and so sometimes starts without its sound.
fn with_card(flash: Vec<u8>, files: &[(String, Vec<u8>)]) -> Machine {
    let mut m = Machine::from_reset(dumps().0, flash);
    let id = image::load(&image::dumps_dir().join("flash-identity.bin")).unwrap();
    m.bus.per.flash.set_identity(&id).unwrap();
    m.bus.per.sdc.card = Some(Card::new(cardimage::with_files(files).unwrap()));
    m
}

/// The stock firmware and the BootROM do none of what the emulator takes for a mistake.
fn channels_are_reset(m: &Machine) {
    assert_eq!(m.bus.per.dma.mistake, None);
}

/// The home screen is drawn, and the button of code 1 opens the camera; nothing faults later.
fn home_works(m: &mut Machine) {
    m.bus.per.sys.power = 0;
    assert_eq!(m.run(60_000_000, &[], |_| ()), Stop::Limit);
    let s = &m.bus.screen;
    assert_eq!((s.width, s.height), (320, 240));
    assert!(s.pixels.iter().any(|b| *b != 0), "the screen is black");
    m.bus.per.adc.button = BUTTONS.iter().position(|b| *b == 1);
    assert_eq!(m.run(15_000_000, &[], |_| ()), Stop::Limit);
    // The stock firmware acts when the button is let go
    m.bus.per.adc.button = None;
    let limit = m.cpu.steps + 20_000_000;
    runs_to(m, "app start camera", limit);
    assert_eq!(m.run(400_000_000, &[], |_| ()), Stop::Limit);
    // All the tasks still come to wait
    assert_eq!(m.run(100_000_000, &[IDLE], |_| ()), Stop::Breakpoint(IDLE));
    channels_are_reset(m);
}

/// With the numbers of the camera's flash chip its check passes, as on the camera (seen: 128 and 1). Each press moves
/// the selection and gives new pictures; after the sixth they come again.
#[test]
fn home_menu_has_six_icons() {
    let mut m = with_card(dumps().1, &[]);
    runs_to(&mut m, "home : start", 400_000_000);
    assert_eq!((m.bus.peek32(0xb36c0), m.bus.peek32(0xb39c4)), (128, 1));
    m.bus.per.sys.power = 0;
    assert_eq!(m.run(60_000_000, &[], |_| ()), Stop::Limit);
    let mut seen = std::collections::HashSet::new();
    for press in 1..=12 {
        for button in [BUTTONS.iter().position(|b| *b == 8), None] {
            m.bus.per.adc.button = button;
            for _ in 0..10 {
                assert_eq!(m.run(2_000_000, &[], |_| ()), Stop::Limit);
                seen.insert(m.bus.screen.pixels.clone());
            }
        }
        // The selected icon blinks: one more picture shows none selected
        let expected = press.min(6);
        assert!((expected..=7).contains(&seen.len()), "press {press}");
    }
    assert_eq!(seen.len(), 7);
}

/// Presses a button for a moment, and leaves the time to act on it.
fn press(m: &mut Machine, code: u32) {
    m.bus.per.adc.button = BUTTONS.iter().position(|b| *b == code);
    assert_eq!(m.run(11_000_000, &[], |_| ()), Stop::Limit);
    m.bus.per.adc.button = None;
    assert_eq!(m.run(36_000_000, &[], |_| ()), Stop::Limit);
}

/// Tool, Calculator: the background is a JPEG picture, decompressed and scaled by the hardware.
#[test]
fn calculator_has_its_background() {
    let mut m = with_card(dumps().1, &[]);
    runs_to(&mut m, "home : start", 400_000_000);
    m.bus.per.sys.power = 0;
    assert_eq!(m.run(150_000_000, &[], |_| ()), Stop::Limit);
    for code in [8, 8, 8, 8, 1] {
        press(&mut m, code);
    }
    assert_eq!(m.run(70_000_000, &[], |_| ()), Stop::Limit);
    for code in [8, 8, 1] {
        press(&mut m, code);
    }
    let s = &m.bus.screen;
    let rgba = s.rgba();
    let near = |x: usize, y: usize, colour: [u8; 3]| {
        let p = &rgba[4 * (y * s.width + x)..][..3];
        let close = p.iter().zip(&colour).all(|(a, b)| a.abs_diff(*b) < 24);
        assert!(close, "({x}, {y}) is {p:?}, not {colour:?}");
    };
    // Dark blue above the keys; the key 9 and the key =
    near(20, 20, [48, 0, 150]);
    near(300, 60, [48, 0, 150]);
    near(180, 128, [16, 182, 255]);
    near(300, 210, [214, 60, 60]);
    channels_are_reset(&m);
}

#[test]
fn without_a_card() {
    let (rom, flash) = dumps();
    let before = flash.clone();
    let mut m = Machine::from_reset(rom, flash);
    // The BootROM copies the stock firmware and jumps to it
    while !m.bus.sdram_at_0 {
        assert_eq!(m.run(1, &[], |_| ()), Stop::Limit);
        assert!(m.cpu.steps < 1_000_000);
    }
    assert_eq!(m.run(1_000_000, &[0], |_| ()), Stop::Breakpoint(0));
    println!("firmware entered after {} instructions", m.cpu.steps);
    assert!(
        m.bus.sdram[..image::FW_SIZE] == before[image::FW_OFFSET..][..image::FW_SIZE],
        "copy differs"
    );
    runs_to(&mut m, "home : start", 400_000_000);
    home_works(&mut m);
    assert!(m.bus.per.flash.data == before, "the flash changed");
}

#[test]
fn with_an_empty_card() {
    let (_, flash) = dumps();
    let mut m = with_card(flash.clone(), &[]);
    // The home menu waits for the end of the start-up sound
    let out = runs_to(&mut m, "sdc normal", 100_000_000);
    assert!(out.contains("audio player : MAX-ADPCM"), "{out}");
    assert!(!out.contains("home : start"), "{out}");
    runs_to(&mut m, "home : start", 400_000_000);
    home_works(&mut m);
    assert!(m.bus.per.flash.data == flash, "the flash changed");
}

/// The same start in one run and in runs of several lengths: after each, all is the same.
#[test]
fn dividing_a_run_changes_nothing() {
    for card in [true, false] {
        let start = |length: u64| {
            let mut m = with_card(dumps().1, &[]);
            if !card {
                m.bus.per.sdc.card = None;
            }
            while m.cpu.steps < 45_000_000 {
                let left = 45_000_000 - m.cpu.steps;
                assert_eq!(m.run(length.min(left), &[], |_| ()), Stop::Limit);
            }
            m
        };
        let whole = start(u64::MAX);
        for length in [1_000_000, 920_022, 99_991, 700, 1] {
            let m = start(length);
            assert_eq!(m.cpu.steps, whole.cpu.steps, "{length}");
            assert_eq!(m.cpu.cpsr(), whole.cpu.cpsr(), "{length}");
            for r in 0..16 {
                assert_eq!(m.cpu.reg(r), whole.cpu.reg(r), "{length}, r{r}");
            }
            assert!(m.bus.sdram == whole.bus.sdram, "{length}: SDRAM");
            assert!(m.bus.sram == whole.bus.sram, "{length}: internal RAM");
            let played = |m: &Machine| m.bus.per.dac.samples.clone();
            assert!(played(&m) == played(&whole), "{length}: sound");
            assert!(m.bus.screen.pixels == whole.bus.screen.pixels, "{length}");
        }
    }
}

/// The check of the flash chip failed: a sound is dropped when the random number, modulo 4, is 1 (0x65B1C).
#[test]
fn unknown_flash_chip_loses_sounds() {
    for random in 0..4 {
        let (rom, flash) = dumps();
        let mut m = Machine::from_reset(rom, flash);
        let mut asked = false;
        let mut out = String::new();
        let stop = m.run(26_000_000, &[], |m| {
            if m.cpu.pc() == 0x65b20 {
                asked = true;
                m.cpu.set_reg(0, random);
            }
            if let Some(t) = debug::debug_print(m) {
                out += &t;
            }
        });
        assert_eq!(stop, Stop::Limit);
        assert!(asked, "{out}");
        assert_eq!(out.contains("audio player : mixer"), random != 1, "{out}");
    }
}

/// The updater writes a file of any length: it erases the whole chip first, then writes what there is.
#[test]
fn updater_takes_a_short_file() {
    let (_, flash) = dumps();
    let len = 0x1_0000;
    let file = ("xno_upgrade.bin".into(), flash[..len].to_vec());
    let mut m = with_card(flash.clone(), &[file]);
    runs_to(&mut m, "upgrade start", 400_000_000);
    assert_eq!(m.run(500_000_000, &[], |_| ()), Stop::Limit);
    let now = &m.bus.per.flash.data;
    println!("{} erases", m.bus.per.flash.erases);
    assert!(now[..len] == flash[..len], "the file was not written");
    assert!(
        now[len..].iter().all(|b| *b == 0xff),
        "the rest is not blank"
    );
}

/// The whole file of ../tools/mkupdate.py. Slow: cargo test --release -- --ignored
#[test]
#[ignore]
fn updater_writes_the_unlock_patch() {
    let (_, flash) = dumps();
    let mut patched = flash.clone();
    image::patch_usb_unlock(&mut patched).unwrap();
    let mut m = with_card(flash, &[("xno_upgrade.bin".into(), patched.clone())]);
    runs_to(&mut m, "upgrade start", 400_000_000);
    while m.bus.per.flash.data != patched {
        assert_eq!(m.run(100_000_000, &[], |_| ()), Stop::Limit);
        assert!(m.cpu.steps < 12_000_000_000, "not finished");
    }
    println!(
        "written by instruction {}, {} erases, {} pages",
        m.cpu.steps, m.bus.per.flash.erases, m.bus.per.flash.programs
    );
}

/// Holds a button for `seconds` of the camera, then lets go of it.
fn hold(m: &mut Machine, code: u32, seconds: f64) {
    m.bus.per.adc.button = BUTTONS.iter().position(|b| *b == code);
    wait(m, seconds);
    m.bus.per.adc.button = None;
    wait(m, 0.3);
}

fn wait(m: &mut Machine, seconds: f64) {
    let steps = seconds * m.bus.per.sys.cpu_hz() as f64 / CYCLES_PER_INSTRUCTION as f64;
    assert_eq!(m.run(steps as u64, &[], |_| ()), Stop::Limit);
}

/// Button 2 held switches the projector on, and off again; a short press does not. Camera switches it off.
#[test]
fn projector() {
    let mut m = with_card(dumps().1, &[]);
    runs_to(&mut m, "home : start", 400_000_000);
    m.bus.per.sys.power = 0;
    // The stock firmware refuses in the first 5 seconds
    hold(&mut m, 2, 1.2);
    assert!(m.bus.projection().is_none(), "on too early");
    wait(&mut m, 4.0);
    hold(&mut m, 2, 0.3);
    assert!(m.bus.projection().is_none(), "on after a short press");

    hold(&mut m, 2, 1.2);
    let shown = m.bus.projection().expect("the projector stays off");
    assert_eq!((shown.width, shown.height), (320, 240));
    assert!(shown.pixels.iter().any(|b| *b != 0), "it shows black");
    assert!(m.bus.per.drives(pins::BACKLIGHT), "the screen went dark");
    hold(&mut m, 2, 1.2);
    assert!(m.bus.projection().is_none(), "the projector stays on");

    hold(&mut m, 2, 1.2);
    assert!(m.bus.projection().is_some());
    hold(&mut m, 12, 0.15);
    wait(&mut m, 2.0);
    assert!(m.bus.projection().is_none(), "still on in Camera");
    hold(&mut m, 2, 1.2);
    assert!(m.bus.projection().is_none(), "switched on in Camera");
    channels_are_reset(&m);
}
