//! Images for the flash, made by `../../image.py`: which program starts, from the chip's reset on. Pictures go to
//! `sdk/target/pictures`.
use h92_app_tests::{built, dump};
use h92emu::machine::{Machine, Stop};
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

/// Key codes of the stock firmware
const PROJECTOR: u32 = 2;
const OK: u32 = 1;
const RIGHT: u32 = 8;
const SHUTTER: u32 = 12;
/// The BootROM's USB loop (read)
const USB_LOOP: u32 = 0xF000_37A8;
const STAGE: usize = 0x7F_C000;
const OURS: usize = 0x70_0000;
const SLOTS: [usize; 2] = [0x10_0000, 0x40_0000];

fn target(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
    std::fs::create_dir_all(&folder).unwrap();
    folder.join(name)
}

fn image(what: &str) -> Vec<u8> {
    let elf = built("firmware", "--bin", "firmware");
    let out = target(&format!("../{what}.bin"));
    let files = if what == "rehearse" {
        vec![&out]
    } else {
        vec![&elf, &out]
    };
    let tool = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../image.py");
    let mut python = Command::new("python3");
    for (key, _) in std::env::vars() {
        if key.starts_with("CARGO") || key.starts_with("RUSTUP_TOOLCHAIN") || key.starts_with("RUSTC") {
            python.env_remove(key);
        }
    }
    let done = python.arg(tool).arg(what).args(files).status().unwrap();
    assert!(done.success());
    std::fs::read(out).unwrap()
}
fn beside() -> Vec<u8> {
    static IMAGE: OnceLock<Vec<u8>> = OnceLock::new();
    IMAGE.get_or_init(|| image("beside")).clone()
}
fn alone() -> Vec<u8> {
    static IMAGE: OnceLock<Vec<u8>> = OnceLock::new();
    IMAGE.get_or_init(|| image("alone")).clone()
}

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
    let elf = std::fs::read(built("firmware", "--bin", "firmware")).unwrap();
    let start = &m.bus.sdram[..0x100];
    let (_, first) = *h92emu::elf::App::new(&elf).unwrap().segments.first().unwrap();
    match start {
        s if s == &stock[0x200..0x300] => Runs::Stock,
        s if s == &first[..0x100] => Runs::Ours,
        s => panic!("neither runs: {s:02x?}"),
    }
}

#[test]
fn beside_the_stock_firmware() {
    let m = switch_on(beside(), None);
    assert_eq!(runs(&m, "ours"), Runs::Ours);
    let m = switch_on(beside(), Some(PROJECTOR));
    assert_eq!(runs(&m, "stock"), Runs::Stock);
    assert!(m.bus.screen.rgb() == switch_on(dump("flash.bin"), None).bus.screen.rgb());
    // Any other key has no effect
    let m = switch_on(beside(), Some(RIGHT));
    assert_eq!(runs(&m, "other-key"), Runs::Ours);
    assert_eq!(m.bus.per.flash.erases, 0);
}

#[test]
fn a_damaged_program_is_passed_over() {
    let mut flash = beside();
    flash[OURS + 0x2_0000] ^= 1;
    assert_eq!(runs(&switch_on(flash.clone(), None), "ours-damaged"), Runs::Stock);
    // Its record blank, as when the writing was cut short
    flash[OURS..OURS + 0x1000].fill(0xFF);
    assert_eq!(runs(&switch_on(flash, None), "ours-blank"), Runs::Stock);
    let mut flash = beside();
    flash[0x8_0000] ^= 1;
    let m = switch_on(flash, Some(PROJECTOR));
    assert_eq!(runs(&m, "stock-damaged"), Runs::Ours);
}

#[test]
fn alone_the_newest_starts() {
    let mut flash = alone();
    assert_eq!(runs(&switch_on(flash.clone(), None), "alone"), Runs::Ours);
    // With one program only, the key changes nothing
    assert_eq!(
        runs(&switch_on(flash.clone(), Some(PROJECTOR)), "alone-key"),
        Runs::Ours
    );
    // The stock firmware as the older one, as it can be told apart
    let stock = dump("flash.bin")[0x200..0x200 + 0xB_5400].to_vec();
    let put = |flash: &mut Vec<u8>, number: u32| {
        let at = SLOTS[1];
        let mut r = b"H92F".to_vec();
        for w in [number, at as u32 + 0x100, stock.len() as u32, crc32(&stock)] {
            r.extend(w.to_le_bytes());
        }
        r.extend(crc32(&r).to_le_bytes());
        flash[at..at + r.len()].copy_from_slice(&r);
        flash[at + 0x100..][..stock.len()].copy_from_slice(&stock);
    };
    put(&mut flash, 0);
    let m = switch_on(flash.clone(), None);
    assert_eq!(runs(&m, "newest"), Runs::Ours);
    let m = switch_on(flash.clone(), Some(PROJECTOR));
    assert_eq!(runs(&m, "older"), Runs::Stock);
    put(&mut flash, 2);
    assert_eq!(runs(&switch_on(flash, None), "newest-2"), Runs::Stock);
}
fn crc32(d: &[u8]) -> u32 {
    !d.iter().fold(!0, |c, b| {
        (0..8).fold(
            c ^ *b as u32,
            |c, _| if c & 1 != 0 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 },
        )
    })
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
    let mut flash = alone();
    flash[SLOTS[0] + 0x1000] ^= 1;
    let mut m = usb(flash);
    // It stays there: no watchdog
    assert_eq!(m.run_for(20.0), Stop::Limit);
    assert!(
        m.last_pcs(64).iter().all(|pc| *pc >= 0xF000_0000),
        "{:x?}",
        m.last_pcs(8)
    );
    // The header lost, as when the installation was cut short
    let mut flash = beside();
    flash[..0x1000].fill(0xFF);
    usb(flash);
}

/// Without a card its photos go to the flash. There are 18 places before ours; the oldest photo then gives way.
#[test]
fn the_stock_firmwares_photos_stay_out() {
    const PHOTOS: std::ops::Range<usize> = 0x5D_A000..0x6F_B000;
    let before = beside();
    let mut m = switch_on(before.clone(), Some(PROJECTOR));
    let mut taken = 0;
    for i in 0..22 {
        m.hold(Some(SHUTTER));
        m.run_for(0.2);
        m.hold(None);
        m.run_for(2.5);
        let list = &m.bus.per.flash.data[PHOTOS.start..];
        taken = taken.max(list[4]);
        assert!(i < 3 || taken > 1, "no photo in the flash");
    }
    let after = &m.bus.per.flash.data;
    let changed: Vec<usize> = (0..after.len())
        .step_by(0x1000)
        .filter(|&a| after[a..a + 0x1000] != before[a..a + 0x1000])
        .collect();
    assert!(
        changed.iter().any(|a| *a > 0x6E_0000),
        "the last place was not used: {changed:x?}"
    );
    assert!(after[..0x5C_9000] == before[..0x5C_9000] && after[PHOTOS.end..] == before[PHOTOS.end..]);
}

fn rehearsal_app() -> Vec<u8> {
    static APP: OnceLock<Vec<u8>> = OnceLock::new();
    APP.get_or_init(|| image("rehearse")).clone()
}
/// The first stage from RAM, on a camera whose flash is as the stock firmware's maker left it.
fn rehearse() -> Machine {
    let elf = rehearsal_app();
    let mut m = switch_on(dump("flash.bin"), None);
    m.take_over(&elf).unwrap();
    m.bus.sdram[..0x100].fill(0);
    m.take_sound();
    m.bus.log.entries.clear();
    m
}
/// On, up to the home menu, then through it to the first song of the card, which plays for a second
fn play_music(m: &mut Machine) {
    // 5 s of silence: MPEG-1 layer III, 128 kbit/s, 44100 Hz
    let mut frame = vec![0u8; 417];
    frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0xC0]);
    m.insert_card(&[("MP3/A.MP3".into(), frame.repeat(200))]).unwrap();
    m.power_key(true);
    assert_eq!(m.run_for(1.5), Stop::Limit);
    m.power_key(false);
    assert_eq!(m.run_for(4.5), Stop::Limit);
    for (key, seconds) in [
        (RIGHT, 0.6),
        (RIGHT, 0.6),
        (RIGHT, 0.6),
        (OK, 2.0),
        (OK, 2.0),
        (OK, 1.0),
    ] {
        m.hold(Some(key));
        assert_eq!(m.run_for(0.2), Stop::Limit);
        m.hold(None);
        assert_eq!(m.run_for(seconds), Stop::Limit);
    }
}
/// Different values that were written to a register, the first of each instruction
fn written(m: &Machine, register: u32) -> Vec<u32> {
    let entries = m.bus.log.entries.iter();
    let writes = entries.filter(|((a, write, ..), _)| *write && *a == register);
    writes.flat_map(|(_, e)| e.values.clone()).collect()
}
const DAC: u32 = 0xC00E_0000;
const VOLUME: u32 = 0xC00E_002C;

/// The stock firmware runs, and no sound can leave the camera, whatever is opened: nothing is sent to the output, whose volume
/// stays 0 and whose last stage stays off.
#[test]
fn rehearsal() {
    let mut m = rehearse();
    m.power_key(true);
    assert_eq!(m.run_for(1.5), Stop::Limit);
    m.power_key(false);
    assert_eq!(m.run_for(4.5), Stop::Limit);
    assert_eq!(runs(&m, "rehearsal"), Runs::Stock);
    assert_eq!(m.bus.per.flash.erases, 0);

    let mut m = rehearse();
    play_music(&mut m);
    std::fs::write(target("boot-rehearsal-music.ppm"), m.bus.screen.ppm()).unwrap();
    assert_eq!(m.take_sound().len(), 0);
    let (dac, volume) = (written(&m, DAC), written(&m, VOLUME));
    assert!(!dac.is_empty() && dac.iter().all(|v| v & 0xF == 0), "{dac:x?}");
    assert!(
        !volume.is_empty() && volume.iter().all(|v| v & 0x3F == 0),
        "{volume:x?}"
    );

    // With the same keys, as it is in the flash
    let mut m = switch_on(dump("flash.bin"), None);
    m.restart();
    m.take_sound();
    m.bus.log.entries.clear();
    play_music(&mut m);
    assert!(m.take_sound().len() > 30_000);
    assert!(written(&m, DAC).iter().any(|v| v & 0xF == 0xF));
    assert!(written(&m, VOLUME).iter().any(|v| v & 0x3F != 0));
}

/// `run_app.py` takes the rehearsal for silent; the first stage as it goes to the flash is not marked so, nor changed: it has none of
/// the words that silence the stock firmware.
#[test]
fn only_the_rehearsal_is_silent() {
    let check = |elf: &[u8]| {
        let file = target(&format!("../silent-{}.elf", elf.len()));
        std::fs::write(&file, elf).unwrap();
        let tools = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools");
        let ask = "import sys; sys.path.insert(0,sys.argv[1]); import run_app as r; b=open(sys.argv[2],'rb').read(); r.parse(b); print(r.silent(b))";
        let done = Command::new("python3")
            .args(["-B", "-c", ask])
            .arg(tools)
            .arg(&file)
            .output()
            .unwrap();
        std::fs::remove_file(file).unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        String::from_utf8(done.stdout).unwrap().trim() == "True"
    };
    let rehearsal = rehearsal_app();
    assert!(check(&rehearsal));
    assert!(!check(&std::fs::read(built("boot", "--bin", "boot")).unwrap()));
    let has = |d: &[u8], word: u32| d.windows(4).any(|w| w == word.to_le_bytes());
    // What it looks for in the stock firmware
    for word in [0xE59F_0328, 0x1381_100F] {
        assert!(has(&rehearsal, word) && !has(&beside()[STAGE..], word), "{word:#x}");
    }
}

/// A stock firmware that is not whole does not start, silent or not.
#[test]
fn rehearsal_with_a_damaged_flash() {
    let elf = rehearsal_app();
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
    assert!(beside()[STAGE + 0x1000..].iter().all(|b| *b == 0xFF));
}
