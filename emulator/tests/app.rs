//! Apps of ours, ELF files that have the whole camera: tests/data/app.s, built by ../tools/ram/build.py.
use h92emu::elf;
use h92emu::image;
use h92emu::machine::{Machine, Stop};
#[path = "common/camera.rs"]
mod camera;

const SET_UP: u32 = 1;
const ENDLESS: u32 = 2;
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
    let mut c = camera::Camera::new("2026-12-30T12:00:00", Some(&[]));
    c.switch_on();
    let mut m = c.m;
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
