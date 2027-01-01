//! DOOM (../../../doom), if `DOOM_WAD` says where doom1.wad is: started from the launcher, with its sound, and back.
//! `doom/test.py` tests the game itself.
use fatfs::FatType;
use h92_app_tests::{Camera, SECOND, built, empty_card, fill, section};
use std::path::Path;
use std::process::Command;

const OK: u32 = 1;

/// The ELF file as `install.py` puts it on a card.
fn installed() -> Vec<u8> {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let run = |tool: &str, args: &[&str]| {
        let done = Command::new("python3").arg(top.join(tool)).args(args).status().unwrap();
        assert!(done.success(), "{tool}");
    };
    run("doom/build.py", &[]);
    let card = std::env::temp_dir().join(format!("sdk-tests-{}-doom", std::process::id()));
    std::fs::create_dir_all(&card).unwrap();
    let elf = top.join("doom/build/doom.elf");
    run("sdk/install.py", &[card.to_str().unwrap(), elf.to_str().unwrap()]);
    let elf = std::fs::read(card.join("APPS/DOOM.ELF")).unwrap();
    std::fs::remove_dir_all(&card).unwrap();
    elf
}

#[test]
fn doom_from_the_launcher() {
    let Some(wad) = std::env::var_os("DOOM_WAD") else {
        println!("not tested: DOOM_WAD is not set");
        return;
    };
    let (wad, doom) = (std::fs::read(wad).unwrap(), installed());
    let about = section(&doom, ".h92.about").unwrap();
    assert!(about.starts_with(b"\x04\x20DOOM") && about.len() == 6 + 2 * 32 * 32);

    let launcher = std::fs::read(built("launcher", "--bin", "launcher")).unwrap();
    for start in [Camera::with_app, Camera::taken_over] {
        let mut card = empty_card(40, FatType::Fat32);
        fill(&mut card, &[("APPS/DOOM.ELF", &doom), ("APPS/doom1.wad", &wad)]);
        let mut c = start(Some(card), &launcher);
        c.until_said(8 * SECOND, "launcher: 1 apps in APPS, 0 is selected\n");
        // The stock firmware's own sound, if any, is over
        c.run(SECOND / 2);
        c.m.take_sound();
        let (mut samples, mut heard) = (0, 0);
        let mut wait = |c: &mut Camera, tenths: u32| {
            for _ in 0..tenths * 5 {
                c.run(SECOND / 50);
                let sound = c.m.take_sound();
                samples += sound.len();
                heard += sound.iter().filter(|s| **s != 0).count();
            }
        };
        let press = |c: &mut Camera, wait: &mut dyn FnMut(&mut Camera, u32), button, tenths| {
            c.m.hold(Some(button));
            wait(c, 1);
            c.m.hold(None);
            wait(c, tenths);
        };
        c.m.bus.per.uart.out.clear();
        press(&mut c, &mut wait, OK, 25);
        picture(&c, "doom-start");
        assert!(c.said().contains("Press OK to start"), "{}", c.said());
        // The title, with its music; the menu, New Game, the skill
        for tenths in [30, 5, 5, 30] {
            press(&mut c, &mut wait, OK, tenths);
        }
        assert!(c.said().contains("E1M1: loaded"), "{}", c.said());
        picture(&c, "doom-level");
        // Shots, steps, turns
        for button in [OK, 2, 8, OK, 7, 12, OK] {
            press(&mut c, &mut wait, button, 5);
        }
        // The menu's sounds, then home
        c.m.power_button(true);
        wait(&mut c, 32);
        c.m.power_button(false);
        wait(&mut c, 10);
        assert!(
            c.said().contains("launcher: 1 apps in APPS, 0 is selected"),
            "{}",
            c.said()
        );
        picture(&c, "doom-back");
        println!("{samples} samples, {heard} not 0");
        assert!(samples > 100_000 && heard > samples / 4);
    }
}

/// Keeps what the screen shows, if the environment asks for it.
fn picture(c: &Camera, name: &str) {
    if let Some(folder) = std::env::var_os("PICTURES") {
        let file = Path::new(&folder).join(name).with_extension("ppm");
        std::fs::write(file, c.m.bus.screen.ppm()).unwrap();
    }
}
