//! The stock firmware's Entertainment, Tool and Setting, its power-off, and the cable.
#[path = "common/camera.rs"]
mod camera;
use camera::{Camera, LEFT, OK, RIGHT};
use h92emu::machine::Stop;
use h92emu::periph::{pins, rtc::parse_date, sysctl};

const DATE: &str = "2026-12-30T10:00";
/// The settings in the flash, and the sector they are in (run)
const SETTINGS: usize = 0x5c_9000;
/// 1 January of the year of the clock, in days since 1970
const YEAR: usize = SETTINGS + 4;
const THEME: usize = SETTINGS + 0x28;
const CHARGER: u32 = 4;

/// So many frames of MPEG-1 layer III, 128 kbit/s, 44100 Hz, silent
fn mp3(frames: usize) -> Vec<u8> {
    let mut frame = vec![0u8; 417];
    frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0xc0]);
    frame.repeat(frames)
}

/// A year set in Setting, and a theme chosen in Tool, are there after a power-off, and the clock has gone on.
#[test]
fn settings_and_clock_outlive_a_power_off() {
    let mut c = Camera::new(DATE, None);
    c.switch_on();
    c.press(&[RIGHT; 5]);
    c.open();
    c.press(&[RIGHT; 2]);
    c.open();
    c.press(&[RIGHT, RIGHT]); // the year
    c.open();
    c.switch_off();
    let flash = &c.m.bus.per.flash;
    let year = parse_date("2028-01-01T00:00").unwrap() / 86400;
    assert_eq!(flash.data[YEAR..YEAR + 4], (year as u32).to_le_bytes());
    assert_eq!((flash.erases, flash.too_early), (1, 0));
    assert!(!c.m.bus.per.pmu.sleep(86400.0));
    c.m.restart();
    c.switch_on();
    assert!(c.out.contains("onStart : 2028/12/31 10:0"), "{}", c.out);

    let theme = c.m.bus.per.flash.data[THEME];
    c.press(&[RIGHT; 4]);
    c.open();
    c.press(&[RIGHT; 5]);
    c.open();
    c.press(&[RIGHT]);
    c.open();
    c.switch_off();
    assert_ne!(c.m.bus.per.flash.data[THEME], theme);
}

/// The stock firmware sets the alarm and lets it wake the power unit, but forgets it in its own start, and switches off
/// again: see README.md.
#[test]
fn alarm_switches_the_camera_on() {
    let mut c = Camera::new("2027-02-17T00:30", None);
    c.switch_on();
    c.press(&[RIGHT; 4]);
    c.open();
    c.open();
    c.press(&[camera::UP, OK, RIGHT, OK, RIGHT, RIGHT, RIGHT, OK]);
    c.press(&[RIGHT; 5]);
    c.press(&[OK]);
    assert!(c.out.contains("alarm : set 184,1:0"), "{}", c.out);
    c.switch_off();
    assert!(!c.m.bus.per.pmu.sleep(60.0));
    assert!(c.m.bus.per.pmu.sleep(3600.0));
    assert_eq!(c.m.bus.per.pmu.seconds() % 86400, 3600);
    c.m.restart();
    assert_eq!(c.go(2.0), Stop::Off);
}

#[test]
fn charger_and_computer() {
    let mut c = Camera::new(DATE, None);
    c.switch_on();
    c.m.bus.per.sys.power = CHARGER;
    c.run(3.0);
    assert!(c.out.contains("deamon : usb DCIN"), "{}", c.out);
    c.m.bus.per.sys.power = 0;
    c.run(1.0);
    c.m.bus.per.usb.computer = true;
    c.m.bus.per.sys.power = CHARGER;
    c.run_to("usb enter", 3.0);
    c.run(1.0);
    assert!(c.m.bus.per.drives(pins::BACKLIGHT));
    // It switches off when the cable goes
    c.m.bus.per.sys.power = 0;
    assert_eq!(c.go(5.0), Stop::Off);
}

/// Switched off with the charger in, the chip waits for the button, and the watchdog then restarts it.
#[test]
fn button_restarts_a_camera_on_its_charger() {
    let mut c = Camera::new(DATE, None);
    c.m.bus.per.sys.power = CHARGER;
    c.run(1.0);
    c.m.bus.per.sys.power = CHARGER | 1;
    assert_eq!(c.go(3.0), Stop::Reset);
    c.m.restart();
    c.run(1.0);
    c.m.bus.per.sys.power = CHARGER;
    c.run_to("deamon : usb DCIN", 4.0);
}

/// Blue follows the stock firmware, red the charger, with the camera on or off.
#[test]
fn power_light() {
    let light = |c: &Camera| (c.m.bus.per.blue_led(), c.m.bus.per.red_led());
    let mut c = Camera::new(DATE, Some(&[]));
    c.switch_on();
    assert_eq!(light(&c), (true, false));
    // A recording: the blue one changes every second
    c.press(&[RIGHT]);
    c.open();
    c.press(&[12]);
    let mut changes = 0;
    let mut before = light(&c).0;
    for _ in 0..100 {
        c.run(0.05);
        changes += (light(&c).0 != before) as u32;
        before = light(&c).0;
    }
    assert!((4..=5).contains(&changes), "{changes}");
    c.press(&[12]);
    c.run(1.0);
    c.m.bus.per.sys.power = CHARGER;
    c.run(3.0);
    assert_eq!(light(&c), (true, true));
    // Off with the charger in, and then without
    c.m.bus.per.sys.power = CHARGER | 1;
    c.run(3.0);
    c.m.bus.per.sys.power = CHARGER;
    c.run(1.0);
    assert_eq!(light(&c), (false, true));
    c.m.bus.per.sys.power = 0;
    assert_eq!(c.go(1.0), Stop::Off);
    assert_eq!(light(&c), (false, false));

    // The charger comes while the camera is off
    let mut c = Camera::new(DATE, None);
    c.m.bus.per.sys.power = CHARGER;
    c.run(1.0);
    assert_eq!(light(&c), (false, true));
    // Off without a charger
    let mut c = Camera::new(DATE, None);
    c.switch_on();
    c.switch_off();
    assert_eq!(light(&c), (false, false));
}

#[test]
fn empty_battery_switches_off() {
    let mut c = Camera::new(DATE, None);
    c.switch_on();
    c.m.bus.per.adc.battery = 400;
    assert_eq!(c.go(20.0), Stop::Off);
    assert!(c.out.contains("deamon : no power off"), "{}", c.out);
}

/// My music finds the files of the folder MP3 and plays them at their pace.
#[test]
fn music() {
    let frames = 200; // 5.2 s
    let song = |n: &str| (format!("MP3/{n}.MP3"), mp3(frames));
    let mut c = Camera::new(DATE, Some(&[song("A"), song("B")]));
    c.switch_on();
    c.press(&[RIGHT; 3]);
    c.open();
    c.open();
    c.samples.clear();
    c.press(&[OK]);
    c.run(2.0);
    let rate = c.m.bus.per.sound_rate().unwrap();
    assert!(rate.abs_diff(44100) < 100, "{rate}");
    let before = c.samples.len();
    c.run(1.0);
    let got = c.samples.len() - before;
    assert!(got.abs_diff(44100) < 5000, "{got} samples in 1 s");
}

/// Every step of Setting's volume reaches the output.
#[test]
fn volume() {
    let mut c = Camera::new(DATE, None);
    c.switch_on();
    let before = c.m.bus.per.volume();
    c.press(&[RIGHT; 5]);
    c.open();
    c.press(&[RIGHT; 3]);
    c.open();
    c.press(&[RIGHT; 9]);
    assert!(before > 0.0 && before < 0.2, "{before}");
    assert_eq!(c.m.bus.per.volume(), 1.0);
    c.press(&[LEFT]);
    assert!(c.m.bus.per.volume() < 1.0);
}

/// The games take their random numbers from the display unit's register: they must differ.
#[test]
fn random_numbers() {
    let mut c = Camera::new(DATE, None);
    let mut n: Vec<u32> = (0..100)
        .map(|_| c.m.bus.per.read(0xd050_0380, 0).0)
        .collect();
    n.sort();
    n.dedup();
    assert!(n.len() > 90 && n.iter().all(|v| *v < 1 << 15));
}

/// Without a card the stock firmware looks for one all the time: the emulator must not run every turn of that wait.
#[test]
fn waits_for_a_card_without_work() {
    let mut c = Camera::new(DATE, None);
    c.switch_on();
    let start = c.m.cpu.steps;
    let mut run = 0u64;
    assert_eq!(c.m.run(300_000_000, &[], |_| run += 1), Stop::Limit);
    let share = run as f64 / (c.m.cpu.steps - start) as f64;
    assert!(share < 0.2, "{share}");
}

/// The sound of a button, 3286 samples in the stock firmware, is played once and whole.
#[test]
fn button_sound() {
    let mut c = Camera::new(DATE, Some(&[]));
    c.switch_on();
    c.samples.clear();
    c.press(&[RIGHT]);
    c.run(0.5);
    assert_eq!(c.m.bus.per.sound_rate(), Some(16000));
    let end = c.samples.iter().rposition(|s| *s != 0).unwrap();
    let start = c.samples.iter().position(|s| *s != 0).unwrap();
    println!("{} samples, {start} to {end}", c.samples.len());
    assert!((2800..=3286).contains(&(end - start + 1)));
}

#[test]
fn watchdog() {
    let mut s = sysctl::SysCtl::default();
    // The two keys, without which the control does not change
    s.write(0x88, 0xa12b);
    s.write(0x8c, 0x2495);
    s.write(0x28, 0x8002);
    let half = s.cpu_hz() / 2;
    s.advance(half);
    assert_eq!(s.end(), None);
    s.write(0x2c, 0xa005);
    s.advance(half);
    assert_eq!(s.end(), None);
    s.advance(2);
    assert_eq!(s.end(), Some(sysctl::End::Reset));
}
