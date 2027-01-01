//! The image sensor sends pictures when another program takes the memory over: none may arrive there.
use fatfs::FatType;
use h92_app_tests::{Camera, SECOND, built, empty_card, stock_firmware};
use h92emu::elf::App;
use h92emu::image::patch_usb_unlock;
use h92emu::machine::{Machine, Stop};
use h92emu::periph::sdc::Card;
use std::path::Path;

const OK: u32 = 1;

fn read(elf: impl AsRef<Path>) -> Vec<u8> {
    std::fs::read(elf).unwrap()
}
/// The image processor's last line in the memory: the step, and the address
fn last_line(m: &Machine) -> (u64, u32) {
    let lines = m.bus.per.scaler.iter().filter_map(|s| s.last_camera_line);
    lines.max().unwrap_or_default()
}

/// Pictures are arriving; then `leave` lets go of the app, and the next program starts, at address 0. It must be whole
/// there, and for a second nothing comes from the sensor any more.
fn check(c: &mut Camera, leave: impl FnOnce(&mut Camera), next: &[(u32, &[u8])]) {
    c.until_said(8 * SECOND, "sensor: on\n");
    c.run(SECOND / 5);
    let before = c.m.cpu.steps;
    c.run(SECOND / 5);
    assert!(last_line(&c.m).0 > before, "no pictures");

    leave(c);
    assert_eq!(c.m.run(5 * SECOND, &[0], |_| {}), Stop::Breakpoint(0));
    let started = c.m.cpu.steps;
    assert!(last_line(&c.m).0 > before + SECOND / 5, "the sensor was off already");
    for (at, d) in next {
        let there = c.m.bus.peek(*at, d.len());
        let wrong = there.iter().zip(*d).position(|(a, b)| a != b);
        assert_eq!(wrong, None, "in the part at {at:#x}");
    }
    c.run(SECOND);
    let (step, to) = last_line(&c.m);
    assert!(
        step < started,
        "a line at {to:#x}, {} steps after the start",
        step - started
    );
}

fn card() -> Vec<u8> {
    let apps = [
        ("APPS/HELLO.ELF", built("h92", "--example", "hello")),
        ("APPS/SENSOR.ELF", built("test-apps", "--bin", "sensor_on")),
    ]
    .map(|(name, elf)| (name, read(elf)));
    let mut card = empty_card(40, FatType::Fat32);
    h92_app_tests::files(&mut card).root_dir().create_dir("APPS").unwrap();
    for (name, elf) in &apps {
        let on_it = h92_app_tests::files(&mut card);
        std::io::Write::write_all(&mut on_it.root_dir().create_file(name).unwrap(), elf).unwrap();
    }
    card
}
fn press(c: &mut Camera, button: u32) {
    c.m.hold(Some(button));
    c.run(SECOND / 10);
    c.m.hold(None);
}
/// Started from the launcher, where it is the second in the list
fn from_the_launcher(launcher: &[u8]) -> Camera {
    let mut c = Camera::with_app(Some(card()), launcher);
    c.until_said(8 * SECOND, "2 apps in APPS");
    c.run(SECOND / 5);
    press(&mut c, 12);
    c.run(SECOND / 10);
    press(&mut c, OK);
    c
}

#[test]
fn back_to_the_launcher() {
    let launcher = read(built("launcher", "--bin", "launcher"));
    let mut c = from_the_launcher(&launcher);
    let power_button = |c: &mut Camera| c.m.power_button(true);
    check(&mut c, power_button, &App::new(&launcher).unwrap().segments);
}

#[test]
fn to_another_app() {
    let launcher = read(built("launcher", "--bin", "launcher"));
    let mut c = from_the_launcher(&launcher);
    let hello = read(built("h92", "--example", "hello"));
    let ok = |c: &mut Camera| c.m.hold(Some(OK));
    check(&mut c, ok, &App::new(&hello).unwrap().segments);
}

/// The port opened at 1200 bauds and closed, with a stock firmware that takes apps: otherwise the
/// H92 SDK's own loader comes. The stock firmware is not changed but for a few words (`rt.rs`).
#[test]
fn to_the_stock_firmware_over_usb() {
    let mut m = stock_firmware();
    patch_usb_unlock(&mut m.bus.per.flash.data).unwrap();
    let flash = m.bus.per.flash.data.clone();
    m.bus.per.sdc.card = Some(Card::new(card()));
    m.power_button(true);
    let mut c = Camera { m };
    c.run(SECOND * 3 / 2);
    c.m.power_button(false);
    c.run(SECOND * 4);
    c.m.plug_in_computer();
    c.m.enumerated(4.0).unwrap();
    c.m.bus.per.uart.out.clear();
    c.m.take_over(&read(built("test-apps", "--bin", "sensor_on"))).unwrap();
    // The disk goes first
    assert!(c.m.usb_until(1.0, |m| m.bus.per.usb.host.device.is_none()).unwrap());
    let port = c.m.enumerated(3.0).unwrap();
    assert_eq!(port.strings[1].as_deref(), Some("H92 projector camera"));
    let touch = |c: &mut Camera| {
        c.m.control_out([0x21, 0x22, 3, 0, 0, 0], &[]).unwrap();
        c.m.control_out([0x21, 0x20, 0, 0, 0, 0], &[0xB0, 4, 0, 0, 0, 0, 8])
            .unwrap();
        c.m.control_out([0x21, 0x22, 2, 0, 0, 0], &[]).unwrap();
    };
    let image = &flash[0x200..0x200 + 0xB_5400];
    // Between the words that differ
    let changed = [
        0x2_02B0, 0x2_45CC, 0x2_A7E8, 0x2_A7EC, 0x2_A7F0, 0x2_A8B4, 0x2_A8C0, 0x2_A8C4, 0x2_A8C8, 0x2_A8CC,
    ];
    let mut from = 0;
    let mut parts = vec![];
    for end in changed.into_iter().chain([image.len()]) {
        parts.push((from as u32, &image[from..end]));
        from = end + 4;
    }
    check(&mut c, touch, &parts);
}
