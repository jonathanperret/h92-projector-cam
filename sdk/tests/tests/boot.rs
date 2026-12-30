//! Images for the flash, made by `../../image.py`: which program starts, from the chip's reset on. Pictures go to
//! `sdk/target/pictures`.
use h92_app_tests::{assert_loud, assert_silent, built, built_mute, dump, open_music, song};
use h92emu::machine::{Machine, Stop};
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

/// Key codes of the stock firmware
const PROJECTOR: u32 = 2;
const RIGHT: u32 = 8;
/// The BootROM's USB loop (read)
const USB_LOOP: u32 = 0xF000_37A8;
const STAGE: usize = 0x7F_C000;
const SLOTS: [usize; 2] = [0x10_0000, 0x40_0000];

fn target(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
    std::fs::create_dir_all(&folder).unwrap();
    folder.join(name)
}

/// A run of `image.py`, with no word if it succeeds
fn tool(files: &[&str]) -> Result<(), String> {
    let tool = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../image.py");
    let mut python = Command::new("python3");
    for (key, _) in std::env::vars() {
        if key.starts_with("CARGO") || key.starts_with("RUSTUP_TOOLCHAIN") || key.starts_with("RUSTC") {
            python.env_remove(key);
        }
    }
    let done = python.arg(tool).args(files).output().unwrap();
    let why = String::from_utf8_lossy(&done.stderr).into_owned();
    if done.status.success() { Ok(()) } else { Err(why) }
}
fn made(what: &str, elf: Option<PathBuf>) -> Vec<u8> {
    let out = target(&format!("../{what}.bin"));
    let files: Vec<_> = elf.iter().chain([&out]).map(|f| f.to_str().unwrap()).collect();
    tool(&[&[what], &files[..]].concat()).unwrap();
    std::fs::read(out).unwrap()
}
fn firmware() -> PathBuf {
    built("firmware", "--bin", "firmware")
}
fn image() -> Vec<u8> {
    static IMAGE: OnceLock<Vec<u8>> = OnceLock::new();
    IMAGE.get_or_init(|| made("image", Some(firmware()))).clone()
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
    let start = &m.bus.sdram[..0x100];
    let first = |elf: PathBuf| {
        let elf = std::fs::read(elf).unwrap();
        h92emu::elf::App::new(&elf).unwrap().segments[0].1[..0x100].to_vec()
    };
    match start {
        s if s == &stock[0x200..0x300] => Runs::Stock,
        s if s == first(firmware()) || s == first(built_mute("firmware", "--bin", "firmware")) => Runs::Ours,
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

#[test]
fn the_newest_starts() {
    let mut flash = image();
    let m = switch_on(flash.clone(), None);
    assert_eq!((runs(&m, "ours"), m.bus.per.flash.erases), (Runs::Ours, 0));
    // With one program only, the key changes nothing
    let m = switch_on(flash.clone(), Some(PROJECTOR));
    assert_eq!(runs(&m, "one-key"), Runs::Ours);
    second(&mut flash, 0);
    assert_eq!(runs(&switch_on(flash.clone(), None), "newest"), Runs::Ours);
    let m = switch_on(flash.clone(), Some(PROJECTOR));
    assert_eq!(runs(&m, "older"), Runs::Stock);
    // Any other key has no effect
    let m = switch_on(flash.clone(), Some(RIGHT));
    assert_eq!(runs(&m, "other-key"), Runs::Ours);
    second(&mut flash, 2);
    assert_eq!(runs(&switch_on(flash, None), "newest-2"), Runs::Stock);
}

#[test]
fn a_damaged_program_is_passed_over() {
    let mut whole = image();
    second(&mut whole, 2);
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
    let mut flash = image();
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
    APP.get_or_init(|| made("rehearse", Some(built_mute("firmware", "--bin", "firmware"))))
        .clone()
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

/// The stock firmware runs, and no sound can leave the camera, whatever is opened: nothing is sent to the output, whose volume
/// stays 0 and whose last stage stays off.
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
    assert_silent(&mut m);

    // With the same keys, as it is in the flash
    let mut m = switch_on(dump("flash.bin"), None);
    m.restart();
    m.take_sound();
    m.bus.log.entries.clear();
    play_music(&mut m);
    assert_loud(&mut m);
}

/// The damaged version is passed over, ours starts, with the key held too. The flash is not even read, and nothing is heard.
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
        assert!(m.take_sound().iter().all(|s| *s == 0));
    }
    // Only a mute build
    let out = target("../refused.bin");
    let (elf, out) = (firmware(), out.to_str().unwrap().to_string());
    let why = tool(&["rehearse", elf.to_str().unwrap(), &out]).unwrap_err();
    assert!(why.contains("mute"), "{why}");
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
    let rehearsal = flash_rehearsal();
    assert!(check(&rehearsal) && check(&our_rehearsal()));
    assert!(!check(&std::fs::read(built("boot", "--bin", "boot")).unwrap()));
    let has = |d: &[u8], word: u32| d.windows(4).any(|w| w == word.to_le_bytes());
    // What it looks for in the stock firmware
    for word in [0xE59F_0328, 0x1381_100F] {
        assert!(has(&rehearsal, word) && !has(&image()[STAGE..], word), "{word:#x}");
    }
}

/// A stock firmware that is not whole does not start, silent or not.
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
