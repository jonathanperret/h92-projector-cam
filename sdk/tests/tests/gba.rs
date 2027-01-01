//! The Game Boy Advance (../../../gba), with a cartridge of our own (../../../gba/test/rom.c): what it finds in its
//! console, picture, keys, sound, saved data, and the way back to the launcher.
use fatfs::FatType;
use h92_app_tests::{Camera, SECOND, amplitude, built, close, dump, empty_card, files, fill, read, section};
use h92emu::machine::Machine;
use h92emu::periph::sdc::Card;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

#[path = "common/flash.rs"]
mod flash;

const OK: u32 = 1;
const PROJECTOR: u32 = 2;
const LEFT: u32 = 7;
const RIGHT: u32 = 8;
const SHUTTER: u32 = 12;

const WHITE: [u8; 3] = [255; 3];
const RATE: f64 = 16384.0;

/// Builds one of the files. One test at a time: they all write the same ones.
fn made(tool: &str, file: &str) -> Vec<u8> {
    static BUILDING: Mutex<()> = Mutex::new(());
    let _building = BUILDING.lock().unwrap_or_else(|e| e.into_inner());
    let gba = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gba");
    let done = Command::new("python3").arg(gba.join(tool)).status().unwrap();
    assert!(done.success(), "{tool}");
    std::fs::read(gba.join(file)).unwrap()
}

/// The processor's clock while a game plays, and else
const FAST: u64 = 157_500_000;
const NORMAL: u64 = 144_000_000;

/// The console's pixel (x, y), in the middle of the camera's picture.
fn pixel(c: &Camera, x: usize, y: usize) -> [u8; 3] {
    c.m.bus.screen.pixel(40 + x, 40 + y)
}

/// Left and upper edge of the cartridge's white square, exact to one pixel.
fn square(c: &Camera) -> (usize, usize) {
    for y in 0..144 {
        if let Some(x) = (18..220).find(|x| close(pixel(c, *x, y), WHITE, 8)) {
            return (x, y);
        }
    }
    panic!("no white square");
}

fn press(c: &mut Camera, key: u32, seconds: f64) {
    c.m.hold(Some(key));
    c.run((seconds * SECOND as f64) as u64);
    c.m.hold(None);
    c.run(SECOND / 5);
}

/// The menu that Projector and Left open, and a key in it.
fn menu(c: &mut Camera, key: u32) {
    c.m.hold_two([PROJECTOR, LEFT]);
    c.run(SECOND / 5);
    c.m.hold(None);
    c.run(SECOND / 5);
    c.m.hold(Some(key));
    c.run(SECOND / 5);
}

/// The keys' colour, and how loud 512 and 1024 Hz are.
fn state(c: &mut Camera) -> ([u8; 3], f64, f64) {
    c.run(SECOND / 5);
    c.m.take_sound();
    c.run(SECOND / 4);
    let sound = c.m.take_sound();
    assert!(sound.len() > 3500, "{} samples", sound.len());
    let loud = |hz| amplitude(&sound, hz, RATE);
    (pixel(c, 120, 152), loud(512.0), loud(1024.0))
}

#[test]
fn a_cartridge_from_the_launcher() {
    let (app, rom) = (
        made("build.py", "build/gba.elf"),
        made("test/build.py", "build/test.gba"),
    );
    let about = section(&app, ".h92.about").unwrap();
    assert!(about.starts_with(b"\x09\x20GBA games"));
    let mut card = empty_card(40, FatType::Fat32);
    fill(
        &mut card,
        &[
            ("APPS/GBA.ELF", &app),
            ("ROMS/GBA/another one.gba", &[0; 4096]),
            ("ROMS/GBA/._test.gba", &[0; 4096]),
            ("ROMS/GBA/test.gba", &rom),
        ],
    );
    let launcher = std::fs::read(built("launcher", "--bin", "launcher")).unwrap();
    let mut c = Camera::with_app(Some(card), &launcher);

    for time in 1..=2 {
        c.until_said(8 * SECOND, "launcher: 1 apps in APPS, 0 is selected\n");
        assert_eq!(c.m.bus.per.sys.cpu_hz(), NORMAL);
        c.m.bus.per.uart.out.clear();
        c.run(SECOND / 2);
        press(&mut c, OK, 0.1);
        c.run(SECOND);
        if let Some(folder) = std::env::var_os("PICTURES") {
            std::fs::write(Path::new(&folder).join("gba-list.ppm"), c.m.bus.screen.ppm()).unwrap();
        }
        // The second of two games
        press(&mut c, LEFT, 0.1);
        press(&mut c, OK, 0.1);
        c.until_said(8 * SECOND, "ROMS/GBA/test.sav: written");
        assert!(c.said().contains("test.gba: 32 KiB"), "{}", c.said());
        c.run(SECOND / 5);
        let mut card = c.card().to_vec();
        let saved = read(&files(&mut card), "ROMS/GBA/test.sav");
        assert_eq!(saved.len(), 32 * 1024);
        let text = String::from_utf8_lossy(saved.split(|b| *b == 0xFF).next().unwrap()).into_owned();
        assert!(text.ends_with("timer ok\nall is well ok\n"), "{text}");
        assert_eq!(saved[0x1000], time, "times it was started");

        // Green, black, blue, and the square in its place
        assert!(close(pixel(&c, 4, 20), [0, 255, 0], 8) && close(pixel(&c, 235, 20), [0, 0, 255], 8));
        assert_eq!(pixel(&c, 120, 20), [0; 3]);
        let (x, y) = square(&c);
        assert!((112..114).contains(&x) && (72..74).contains(&y), "{x} {y}");
        let (colour, a, b) = state(&mut c);
        assert!(colour == [0; 3] && a < 20.0 && b < 20.0, "{colour:?} {a} {b}");

        if time == 1 {
            for (key, dx, dy) in [(RIGHT, 1, 0), (SHUTTER, -1, 0), (PROJECTOR, 0, -1), (LEFT, 0, 1)] {
                let from = square(&c);
                press(&mut c, key, 0.5);
                let to = square(&c);
                let moved = |from: usize, to: usize, by: i32| {
                    let d = (to as i32 - from as i32) * by;
                    if by == 0 { to == from } else { (25..36).contains(&d) }
                };
                assert!(
                    moved(from.0, to.0, dx) && moved(from.1, to.1, dy),
                    "{key}: {from:?} {to:?}"
                );
            }
            // A: white, and the console's own tone; B: yellow, and a sound by DMA
            c.m.hold(Some(OK));
            let (colour, a, b) = state(&mut c);
            assert!(
                close(colour, WHITE, 8) && a > 500.0 && b < a / 10.0,
                "{colour:?} {a} {b}"
            );
            c.m.hold(None);
            c.m.power_key(true);
            let (colour, a, b) = state(&mut c);
            assert!(
                close(colour, [255, 255, 0], 8) && b > 500.0 && a < b / 10.0,
                "{colour:?} {a} {b}"
            );
            c.m.power_key(false);
            for (key, expected) in [
                (OK, [255, 0, 255]),
                (PROJECTOR, [0, 255, 255]),
                (LEFT, [132, 132, 255]),
                (RIGHT, [255, 123, 0]),
            ] {
                menu(&mut c, key);
                let (colour, ..) = state(&mut c);
                assert!(close(colour, expected, 8), "{key} in the menu: {colour:?}");
                c.m.hold(None);
                let (colour, ..) = state(&mut c);
                assert_eq!(colour, [0; 3], "{key} let go");
            }
            menu(&mut c, SHUTTER);
            c.m.hold(None);
            assert_eq!(state(&mut c).0, [0; 3]);
            // Faster than the datasheet allows while it plays, and only then: not while the card is used
            assert_eq!(c.m.bus.per.sys.cpu_hz(), FAST);
            c.m.hold_two([PROJECTOR, LEFT]);
            c.run(SECOND / 5);
            c.m.hold(None);
            c.run(SECOND / 5);
            assert_eq!(c.m.bus.per.sys.cpu_hz(), NORMAL);
            press(&mut c, SHUTTER, 0.1);
            assert_eq!(c.m.bus.per.sys.cpu_hz(), FAST);
            // Up and left at once
            let from = square(&c);
            c.m.hold_two([PROJECTOR, SHUTTER]);
            c.run(SECOND / 2);
            c.m.hold(None);
            c.run(SECOND / 5);
            let to = square(&c);
            assert!(to.0 + 20 < from.0 && to.1 + 20 < from.1, "{from:?} {to:?}");
            // Up and B do not switch the projector while a game plays, but do in the menu, whichever comes first
            c.m.hold(Some(PROJECTOR));
            c.m.power_key(true);
            c.run(SECOND / 5);
            assert!(c.m.bus.projection().is_none(), "on in the game");
            c.m.hold(None);
            c.m.power_key(false);
            c.run(SECOND / 5);
            for (projector_first, on) in [(true, true), (false, false)] {
                c.m.hold_two([PROJECTOR, LEFT]);
                c.run(SECOND / 5);
                c.m.hold(None);
                c.run(SECOND / 5);
                c.m.hold(projector_first.then_some(PROJECTOR));
                c.m.power_key(!projector_first);
                c.run(SECOND / 20);
                c.m.hold(Some(PROJECTOR));
                c.m.power_key(true);
                c.run(SECOND / 5);
                c.m.hold(None);
                c.m.power_key(false);
                c.run(SECOND / 5);
                assert_eq!(c.m.bus.projection().is_some(), on);
                // The menu is still there
                if let Some(folder) = std::env::var_os("PICTURES") {
                    std::fs::write(Path::new(&folder).join("gba-menu.ppm"), c.m.bus.screen.ppm()).unwrap();
                }
                press(&mut c, SHUTTER, 0.1);
                assert_eq!(state(&mut c).0, [0; 3]);
            }
        }
        if let Some(folder) = std::env::var_os("PICTURES") {
            std::fs::write(Path::new(&folder).join("gba.ppm"), c.m.bus.screen.ppm()).unwrap();
        }
        // The end: by the menu, then by Power for 3 s
        c.m.bus.per.uart.out.clear();
        if time == 1 {
            c.m.hold_two([PROJECTOR, LEFT]);
            c.run(SECOND / 5);
            c.m.hold(None);
            c.run(SECOND / 5);
        }
        c.m.power_key(true);
        // `SECOND` is one at 144 MHz: 3.5 of them are 3.2 s while the game plays
        c.run(if time == 1 { SECOND / 5 } else { 35 * SECOND / 10 });
        c.m.power_key(false);
    }
    c.until_said(8 * SECOND, "launcher: 1 apps in APPS, 0 is selected\n");
    assert_eq!(c.m.bus.per.sys.cpu_hz(), NORMAL);
}

/// The second menu: Projector and Left twice, then a button.
fn states_menu(c: &mut Camera, key: u32, said: &str) {
    c.m.bus.per.uart.out.clear();
    c.m.hold_two([PROJECTOR, LEFT]);
    c.run(SECOND / 5);
    c.m.hold(None);
    c.run(SECOND / 5);
    menu(c, key);
    c.m.hold(None);
    c.until_said(4 * SECOND, said);
    c.run(SECOND / 5);
}

/// A state brings back the picture and the console's memories, also after the program was started anew. A damaged one, one of
/// another cartridge and what is no state are refused, and the game goes on.
#[test]
fn states() {
    let (app, rom) = (
        made("build.py", "build/gba.elf"),
        made("test/build.py", "build/test.gba"),
    );
    let start = |state: Option<&[u8]>, rom: &[u8]| {
        let mut card = empty_card(40, FatType::Fat32);
        fill(&mut card, &[("ROMS/GBA/test.gba", rom)]);
        if let Some(state) = state {
            fill(&mut card, &[("ROMS/GBA/test.state", state)]);
        }
        let mut c = Camera::with_app(Some(card), &app);
        c.run(SECOND);
        press(&mut c, OK, 0.1);
        c.until_said(8 * SECOND, "ROMS/GBA/test.sav: written");
        c.run(SECOND / 5);
        c
    };
    let mut c = start(None, &rom);
    states_menu(&mut c, RIGHT, "test.state: No state is saved\n");
    press(&mut c, OK, 0.1);
    press(&mut c, RIGHT, 0.5);
    let (place, picture) = (square(&c), c.m.bus.screen.rgb());
    states_menu(&mut c, OK, "test.state: written\n");
    assert!(c.m.bus.screen.rgb() == picture, "another picture after saving");
    let state = read(&files(&mut c.card().to_vec()), "ROMS/GBA/test.state");
    press(&mut c, LEFT, 0.5);
    assert_ne!(square(&c), place);
    states_menu(&mut c, RIGHT, "test.state: read\n");
    assert!(c.m.bus.screen.rgb() == picture, "another picture after loading");
    // It goes on: buttons and sound
    press(&mut c, LEFT, 0.5);
    assert!(square(&c).1 > place.1 + 20);
    c.m.hold(Some(OK));
    let (colour, a, _) = self::state(&mut c);
    assert!(close(colour, WHITE, 8) && a > 500.0, "{colour:?} {a}");
    c.m.hold(None);

    // In a program started anew, with a list that shows the game alone
    let mut c = start(Some(&state), &rom);
    assert_ne!(square(&c), place);
    states_menu(&mut c, RIGHT, "test.state: read\n");
    assert!(c.m.bus.screen.rgb() == picture, "another picture after the start");

    let mut damaged = state.clone();
    damaged[200_000] ^= 1;
    let mut other = rom.clone();
    other[0xBC] ^= 1;
    for (state, rom, said) in [
        (&damaged[..], &rom, "The state is damaged"),
        (&state[..state.len() - 1], &rom, "The state is damaged"),
        (&state[..10], &rom, "The state is damaged"),
        (&[], &rom, "The state is damaged"),
        (&rom[..], &rom, "This is not a state"),
        (&[0x55; 1 << 20], &rom, "This is not a state"),
        (&state[..], &other, "The state is of another game"),
    ] {
        let mut c = start(Some(state), rom);
        let picture = c.m.bus.screen.rgb();
        states_menu(&mut c, RIGHT, &format!("test.state: {said}\n"));
        if let Some(folder) = std::env::var_os("PICTURES") {
            std::fs::write(Path::new(&folder).join("gba-state.ppm"), c.m.bus.screen.ppm()).unwrap();
        }
        press(&mut c, OK, 0.1);
        assert!(c.m.bus.screen.rgb() == picture, "{said}: the game does not go on");
    }
}

/// From the menu of our firmware in the flash, a game of 4 MiB gets the memory of the menu's copy, so it is held whole. Its end
/// brings the menu back as it was, without the power key: written anew from the flash. A small game leaves the copy alone.
#[test]
fn a_large_cartridge_from_the_firmware() {
    let app = made("build.py", "build/gba.elf");
    let rom = made("test/build.py", "build/test.gba");
    let mut large = rom.clone();
    large.resize(4 << 20, 0xFF);
    let mut card = empty_card(40, FatType::Fat32);
    fill(
        &mut card,
        &[
            ("APPS/GBA.ELF", &app),
            ("ROMS/GBA/large.gba", &large),
            ("ROMS/GBA/small.gba", &rom),
        ],
    );
    let mut m = Machine::from_reset(dump("bootrom.bin"), flash::image());
    m.bus.per.sdc.card = Some(Card::new(card));
    let mut c = Camera { m };
    c.m.power_key(true);
    c.until_said(4 * SECOND, "firmware ");
    c.run(SECOND);
    c.m.power_key(false);
    c.run(SECOND / 5);
    for _ in 0..4 {
        press(&mut c, LEFT, 0.1);
    }
    press(&mut c, OK, 0.1);
    c.run(SECOND);
    let list = c.m.bus.screen.rgb();

    for name in ["large", "small"] {
        c.m.bus.per.uart.out.clear();
        press(&mut c, OK, 0.1);
        c.run(3 * SECOND / 2);
        if name == "small" {
            press(&mut c, LEFT, 0.1);
        }
        press(&mut c, OK, 0.1);
        c.until_said(8 * SECOND, &format!("ROMS/GBA/{name}.sav: written"));
        let said = c.said();
        println!("{said}");
        assert_eq!(said.contains("KiB more memory"), name == "large", "{said}");
        assert!(!said.contains("in pages"), "{said}");
        c.run(SECOND / 5);
        c.m.hold_two([PROJECTOR, LEFT]);
        c.run(SECOND / 5);
        c.m.hold(None);
        c.run(SECOND / 5);
        c.m.bus.per.uart.out.clear();
        c.m.power_key(true);
        c.run(SECOND / 10);
        c.m.power_key(false);
        let from = c.m.cpu.steps;
        c.until_said(4 * SECOND, "firmware ");
        println!("{name}: back after {} ms", (c.m.cpu.steps - from) * 1000 / SECOND);
        c.run(2 * SECOND);
        assert!(c.m.bus.screen.rgb() == list, "{name}: not back in the list");
    }
    let saved = read(&files(&mut c.card().to_vec()), "ROMS/GBA/large.sav");
    assert_eq!(saved.len(), 32 * 1024);
}

/// The port's sound by itself, compiled for this computer, with a game that stops now and then (../../../gba/test/sound.c).
#[test]
fn sound_comes_back_after_a_stop() {
    let gba = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gba");
    let program = std::env::temp_dir().join(format!("gba-sound-{}", std::process::id()));
    let mut cc = Command::new("cc");
    cc.arg("-I")
        .arg(gba.join("engine"))
        .arg(gba.join("test/sound.c"))
        .arg("-o")
        .arg(&program);
    assert!(cc.status().unwrap().success());
    let done = Command::new(&program).output().unwrap();
    std::fs::remove_file(&program).unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stdout));
}

/// The processor and the memories, by jsmolka's cartridges (<https://github.com/jsmolka/gba-tests>), if `GBA_TESTS` says
/// where they are. They are not here because their header holds a logo that is not theirs.
#[test]
fn cartridges_of_others() {
    let Some(folder) = std::env::var_os("GBA_TESTS") else {
        println!("not tested: GBA_TESTS is not set");
        return;
    };
    let app = made("build.py", "build/gba.elf");
    for name in ["arm/arm.gba", "thumb/thumb.gba", "memory/memory.gba", "save/none.gba"] {
        let mut card = empty_card(40, FatType::Fat32);
        let rom = std::fs::read(Path::new(&folder).join(name)).unwrap();
        fill(&mut card, &[("ROMS/GBA/test.gba", &rom)]);
        let mut c = Camera::with_app(Some(card), &app);
        c.run(SECOND);
        press(&mut c, OK, 0.1);
        c.run(2 * SECOND);
        // The dark places of the words "All tests passed"; "Failed test 123" has others
        let dark = (0..320 * 20).filter(|i| c.m.bus.screen.pixel(i % 320, 110 + i / 320)[0] < 100);
        let sum = dark.fold(0u32, |sum, i| sum.wrapping_mul(31).wrapping_add(i as u32));
        assert_eq!(sum, ALL_PASSED, "{name}");
    }
}
const ALL_PASSED: u32 = 3_057_656_744;
