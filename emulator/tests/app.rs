//! Apps of ours, ELF files that have the whole camera: tests/data/app.s, built by ../tools/ram/build.py.
use h92emu::cpu::Event;
use h92emu::cpu::Memory;
use h92emu::elf;
use h92emu::image;
use h92emu::machine::{Machine, Stop};
#[path = "common/camera.rs"]
mod camera;

const SET_UP: u32 = 1;
const ENDLESS: u32 = 2;
const NO_PROCESSOR: u32 = 4;
const PORT_ON: u32 = 8;
const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const BLACK: [u8; 3] = [0; 3];

fn app(flags: u32) -> Vec<u8> {
    let mut code = include_bytes!("data/app.bin").to_vec();
    code[0x20..0x24].copy_from_slice(&flags.to_le_bytes());
    elf::make(0, &[(0, &code, code.len() as u32)])
}

fn started(flags: u32) -> Machine {
    let flash = vec![0xff; image::FLASH_SIZE];
    Machine::app(vec![0; image::ROM_SIZE], flash, &app(flags)).unwrap()
}

/// The columns, and the pixel at the right of the top line: the frame buffer is turned
fn corners(m: &Machine) -> [[u8; 3]; 5] {
    [(0, 0), (15, 239), (16, 0), (319, 239), (319, 0)].map(|(x, y)| m.bus.screen.pixel(x, y))
}

#[test]
fn draws_in_the_frame_buffer() {
    let mut m = started(SET_UP);
    assert_eq!(m.run_for(1.0), Stop::Limit);
    assert_eq!(m.serial(), "app\nsent\n");
    assert_eq!(m.bus.refused, None);
    assert_eq!(corners(&m), [RED, RED, GREEN, GREEN, BLUE]);
    assert_eq!(m.bus.screen.count, 1);
    assert_eq!(m.bus.screen.rgb().len(), 320 * 240 * 3);
}

#[test]
fn nothing_without_the_set_up_of_the_panel() {
    let mut m = started(0);
    assert_eq!(m.run_for(1.0), Stop::Limit);
    // The controller sends its picture all the same
    assert_eq!(m.serial(), "app\nsent\n");
    assert!(m.bus.refused.is_some());
    assert_eq!((corners(&m), m.bus.screen.count), ([BLACK; 5], 0));
}

#[test]
fn pictures_without_end() {
    let mut m = started(SET_UP | ENDLESS);
    assert_eq!(m.run_for(1.0), Stop::Limit);
    let n = m.bus.screen.count;
    // What is drawn later shows by itself
    m.bus.poke(0x30_0000 + 2 * 239, &0x1fu16.to_le_bytes());
    assert_eq!(m.run_for(0.5), Stop::Limit);
    assert_eq!(m.bus.screen.pixel(0, 0), BLUE);
    // 16.04 ms each
    assert!((30..=32).contains(&(m.bus.screen.count - n)));
}

#[test]
fn takes_the_place_of_the_stock_firmware() {
    let mut m = home_menu();
    let (pictures, text) = (m.bus.screen.count, m.serial());
    assert!(pictures > 0 && corners(&m) != [BLACK; 5]);
    let flash = m.bus.per.flash.data.clone();
    // The panel is still as the stock firmware set it up
    m.take_over(&app(0)).unwrap();
    assert_eq!(m.run_for(5.0), Stop::Limit);
    assert_eq!(m.serial(), text + "app\nsent\n");
    assert_eq!(corners(&m), [RED, RED, GREEN, GREEN, BLUE]);
    assert_eq!(m.bus.screen.count, pictures + 1);
    assert!(m.bus.per.flash.data == flash);
}

/// The serial port's output holds the data line IOA7 at 1: bit 7 of each byte, with no error for the program. It stays on
/// for the program that comes next, and ends with a reset.
#[test]
fn serial_port_holds_a_data_line() {
    const IOA: u32 = 0xc000_0000;
    const HELD: [[u8; 3]; 5] = [
        [255, 16, 0],
        [255, 16, 0],
        [131, 255, 0],
        [131, 255, 0],
        [131, 16, 255],
    ];
    let mut m = home_menu();
    assert_eq!(m.bus.spoilt, None);
    for (flags, shown) in [(PORT_ON, true), (0, true), (SET_UP, false)] {
        let (pictures, text) = (m.bus.screen.count, m.serial());
        m.take_over(&app(flags)).unwrap();
        assert_eq!(m.run_for(0.2), Stop::Limit);
        assert_eq!(m.serial(), text + "app\nsent\n");
        assert_eq!(corners(&m), HELD);
        // The set-up's commands are wrong ones
        assert_eq!(m.bus.refused.is_none(), shown);
        assert_eq!(m.bus.screen.count, pictures + shown as u64);
        assert!(m.bus.spoilt.unwrap().contains("IOA7"));
    }
    let output = m.bus.read32(IOA + 4) & 0xff;
    assert_eq!((output, m.bus.read32(IOA) & 0xff), (0x2c, 0xac));
    m.bus.write32(0xc007_0008, 0);
    assert_eq!(m.bus.read32(IOA) & 0xff, 0x2c);
    m.take_over(&app(SET_UP)).unwrap();
    assert_eq!(m.run_for(0.2), Stop::Limit);
    assert_eq!((m.bus.refused, m.bus.spoilt), (None, None));
    assert_eq!(corners(&m), [RED, RED, GREEN, GREEN, BLUE]);

    let mut m = started(SET_UP | PORT_ON);
    assert_eq!(m.run_for(0.5), Stop::Limit);
    assert_eq!(
        (m.serial().as_str(), m.bus.screen.count),
        ("app\nsent\n", 0)
    );
    m.restart();
    m.start_app(&app(SET_UP)).unwrap();
    assert_eq!(m.run_for(0.5), Stop::Limit);
    assert_eq!(corners(&m), [RED, RED, GREEN, GREEN, BLUE]);
}

/// With R_PPU_ENABLE at 0 the controller sends zeros, and says as usual that the picture is sent.
#[test]
fn zeros_without_the_picture_processor() {
    let mut m = home_menu();
    m.take_over(&app(NO_PROCESSOR)).unwrap();
    let pictures = m.bus.screen.count;
    assert_eq!(m.run_for(0.2), Stop::Limit);
    assert!(m.serial().ends_with("sent\n"));
    assert_eq!(corners(&m), [BLACK; 5]);
    assert_eq!((m.bus.screen.count, m.bus.refused), (pictures + 1, None));
    assert!(m.bus.spoilt.unwrap().contains("R_PPU_ENABLE"));
}

/// The stock firmware started again without a reset sends its table to a panel that has had it.
#[test]
fn panel_set_up_twice_is_inverted() {
    let mut m = home_menu();
    assert_eq!(m.bus.per.panel.shows(), Some(false));
    let copy = m.bus.per.flash.data[image::FW_OFFSET..][..image::FW_SIZE].to_vec();
    m.bus.poke(0, &copy);
    m.cpu.set_cpsr(0xd3);
    m.cpu.set_pc_bx(0);
    m.power_key(true);
    let pictures = m.bus.screen.count;
    assert_eq!(m.run_for(3.0), Stop::Limit);
    assert!(m.bus.screen.count > pictures && m.bus.refused.is_none());
    assert_eq!(m.bus.per.panel.shows(), Some(true));
    m.restart();
    assert_eq!(m.run_for(3.0), Stop::Limit);
    assert_eq!(m.bus.per.panel.shows(), Some(false));
}

fn home_menu() -> Machine {
    let mut c = camera::Camera::new("2026-12-30T12:00:00", Some(&[]));
    c.switch_on();
    c.m
}

/// ../tools/ram/load.bin beside the stock firmware in its home menu: one command, as its dispatcher gives it. The
/// routine that sends the answer over USB is replaced. Gives the answer, and whether the loader came back.
fn ask_loader(m: &mut Machine, op: u8, body: &[u8]) -> ([u32; 2], bool) {
    const STATE: u32 = 0xbbb6c;
    const CODE: u32 = 0x7f_e000;
    const SEND: u32 = 0x5_cfd0;
    const END: u32 = 0x3f_0000;
    let mut command = vec![0xf1, 0xf1, op];
    command.extend(body);
    command.resize(14, 0);
    m.bus.poke(STATE + 0x3f, &command);
    m.cpu.set_cpsr(0x13 | 0xc0);
    m.cpu.set_reg(13, 0x3e_0000);
    m.cpu.set_reg(14, END);
    m.cpu.set_reg(0, 0xf1f1);
    m.cpu.set_pc_bx(CODE);
    let mut answer = None;
    for _ in 0..20_000_000 {
        match m.cpu.pc() {
            END => return (answer.unwrap(), true),
            0 => return (answer.unwrap(), false),
            SEND => {
                let d = m.bus.peek(m.cpu.reg(0), m.cpu.reg(1) as usize);
                assert_eq!((d.len(), &d[..4]), (12, &b"H92L"[..]));
                let word = |at: usize| u32::from_le_bytes(d[at..at + 4].try_into().unwrap());
                answer = Some([word(4), word(8)]);
                let back = m.cpu.reg(14);
                m.cpu.set_pc_bx(back);
            }
            _ => assert_eq!(m.step(), Event::None),
        }
    }
    panic!("the loader did not return");
}

/// The loader for the camera, and that it leaves the same state as `take_over`
#[test]
fn loader_for_the_camera() {
    const HIGH: u32 = 0x7f_e000;
    let file = app(0);
    let app = elf::App::new(&file).unwrap();
    let mut code = app.segments[0].1.to_vec();
    code.resize(code.len().next_multiple_of(8), 0);
    let mut by_loader = home_menu();
    let loader = image::dumps_dir().join("../tools/ram/load.bin");
    by_loader.bus.poke(HIGH, &image::load(&loader).unwrap());
    let m = &mut by_loader;
    // As if a sound were playing
    for (a, v) in [
        (0xc00e_0000, 0xb80f),
        (0xc00e_002c, 63),
        (0xc002_0080, 0x2060),
    ] {
        m.bus.per.write(a, v, !0, m.cpu.steps);
    }
    let len = code.len();
    let low = (HIGH - len as u32) & !15;
    let numbers = |a: u32, b: u32| [&a.to_be_bytes()[1..], &b.to_be_bytes()[1..]].concat();
    assert_eq!(ask_loader(m, b'R', &numbers(low, HIGH)).0[0], 1);
    for (i, d) in code.chunks(8).enumerate() {
        let body = [&(low + 8 * i as u32).to_be_bytes()[1..], d].concat();
        assert_eq!(ask_loader(m, b'P', &body).0[0], 1);
    }
    // Below the range: refused
    let body = [&(low - 8).to_be_bytes()[1..], &[0; 8]].concat();
    assert_eq!(ask_loader(m, b'P', &body).0[0], 0);
    let crc = code.iter().fold(!0u32, |c, b| {
        (0..8).fold(c ^ *b as u32, |c, _| (c >> 1) ^ ((c & 1) * 0xedb8_8320))
    });
    let got = ask_loader(m, b'C', &numbers(low, len as u32));
    assert_eq!(got, ([1, !crc], true));
    let go = [numbers(len as u32, 0), b"GO!!".to_vec()].concat();
    assert_eq!(ask_loader(m, b'G', &go), ([1, len as u32], false));

    let mut by_emulator = home_menu();
    for (a, v) in [
        (0xc00e_0000, 0xb80f),
        (0xc00e_002c, 63),
        (0xc002_0080, 0x2060),
    ] {
        by_emulator.bus.per.write(a, v, !0, by_emulator.cpu.steps);
    }
    by_emulator.take_over(&file).unwrap();
    let state = |m: &mut Machine| {
        let steps = m.cpu.steps;
        // The registers of the interrupts, the DMA, the display, the clock, the watchdog and the sound
        let regs = [
            0xd010_0020,
            0xd010_0030,
            0xd010_0034,
            0xd010_0038,
            0xd010_0054,
            0xd030_0000,
            0xd030_0040,
            0xd030_0080,
            0xd030_00c0,
            0xd030_01fc,
            0xd050_02c0,
            0xd000_005c,
            0xd000_0028,
            0xc00e_0000,
            0xc00e_002c,
            0xc002_0080,
        ]
        // The first one's flags of the external lines come with time, whether enabled or not
        .map(|a| m.bus.per.read(a, steps).0 & if a == 0xd010_0020 { !0x1c0 } else { !0 });
        let sending = m.bus.per.display.sending();
        (m.cpu.cpsr() & 0xff, m.cpu.pc(), regs, sending)
    };
    assert_eq!(state(&mut by_loader), state(&mut by_emulator));
    let (.., regs, sending) = state(&mut by_loader);
    assert!(!sending);
    // Silent: output stopped, volume 0, timer 4 off
    assert_eq!(regs[13] & 0x4f, 0x40);
    assert_eq!((regs[14] & 0x3f, regs[15] & 0x6000), (0, 0));
    for m in [&mut by_loader, &mut by_emulator] {
        let d = app.segments[0].1;
        assert_eq!(m.bus.peek(0, d.len()), d);
        assert_eq!(m.run_for(3.0), Stop::Limit);
        assert!(m.serial().ends_with("app\nsent\n"));
        assert_eq!(corners(m), [RED, RED, GREEN, GREEN, BLUE]);
        assert!(m.bus.per.volume() == 0.0);
    }
}

#[test]
fn refuses_what_is_no_app() {
    let flash = vec![0xff; image::FLASH_SIZE];
    let flat = include_bytes!("data/app.bin");
    let e = Machine::app(vec![0; image::ROM_SIZE], flash, flat).err();
    assert!(e.unwrap().contains("no ELF"));
}

#[test]
fn what_the_tests_of_apps_use() {
    let mut m = started(0);
    assert!(m.card_files().is_err());
    let files = [("a.txt".to_string(), b"text".to_vec())];
    m.insert_card(&files).unwrap();
    assert_eq!(m.card_files().unwrap(), files);
    m.hold(Some(8));
    assert!(m.bus.per.adc.button.is_some());
    m.hold(None);
    assert!(m.bus.per.adc.button.is_none());
    m.power_key(false);
    assert_eq!(m.bus.per.sys.power, 0);
    assert!(m.take_sound().is_empty());
}

/// An app that changes another bit of the register of the supply, and the power key is let go
#[test]
fn stays_on_without_the_power_key() {
    let mut m = started(SET_UP);
    let v = m.bus.read32(0xd000_0064);
    m.bus.write32(0xd000_0064, v | 0x100);
    m.power_key(false);
    assert_eq!(m.run_for(0.1), Stop::Limit);
}

/// A photo that the stock firmware took
#[test]
fn reads_a_card_that_the_camera_wrote() {
    let mut c = camera::Camera::new("2026-12-30T12:00:00", Some(&[]));
    c.switch_on();
    c.open();
    c.run(2.0);
    c.press(&[12]);
    c.run(3.0);
    let files = c.m.card_files().unwrap();
    let photo = files.iter().find(|f| f.0.ends_with(".JPG"));
    let (name, d) = photo.unwrap_or_else(|| panic!("{:?}", files.iter().map(|f| &f.0)));
    println!("{name}, {} bytes", d.len());
    assert!(name.starts_with("PHOTO/PHO") && d.starts_with(&[0xff, 0xd8]));
}
