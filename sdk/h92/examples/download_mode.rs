//! A trial of the BootROM's USB mode, `1b3f:8006`, which repairs a flash (`h92::usb::restart_to_download_mode`). Nothing is written to
//! the flash, and no button is needed:
//!
//! 1. The screen shows how the chip is, for `LOOK` seconds.
//! 2. The mode comes for `TRIAL` seconds with its loop in this app, so that the app can go on and say what it saw.
//! 3. If the computer has set the device up, the real mode follows `NEXT` seconds later: it stays until the camera is switched
//!    off (RESET, then the power button). If not, the report stays for `REPORT` seconds, then the stock firmware's disk
//!    comes back.
//!
//! From the report the check mark leaves for the real mode at once, any other button for the disk.
#![no_std]
#![no_main]
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::text::Text;
use h92::chip::bootrom;
use h92::prelude::*;

h92::entry!(main);
h92::about!("BootROM USB mode");

const LOOK: u32 = 8;
const TRIAL: u32 = 5;
const NEXT: u32 = 10;
const REPORT: u32 = 60;
/// How long the report of a trial that stopped stays
const STOPPED: u32 = 10;
/// Of `rDLCIF_UDLC`: the computer has chosen the configuration
const CONFIGURED: u32 = 1 << 18;

fn show(h: &mut H92, text: &str) {
    println!("{text}");
    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    let _ = h.screen.clear(Rgb565::BLACK);
    let _ = Text::new(text, Point::new(4, 20), white).draw(&mut h.screen);
    let _ = h.screen.show();
}
fn word(at: u32) -> u32 {
    // SAFETY: registers and memories that can be read without effect
    unsafe { (at as *const u32).read_volatile() }
}
/// The next button, for so long
fn button(h: &mut H92, seconds: u32) -> Option<Button> {
    let start = Instant::now();
    while start.elapsed() < Micros::from_secs(seconds as _) {
        if let Some(Event::Pressed(k)) = h.buttons.poll() {
            return Some(k);
        }
    }
    None
}

fn main(mut h: H92) {
    let (changed, first) = bootrom::changed_variables();
    let ram = word(0) == word(0x2000_0000) && word(0x40) == word(0x2000_0040);
    let text = format!(
        "1. Before\nROM variables changed: {changed}\n first {:x}\nstraps {:x}, clock {} MHz\naddress 0: {}\nSYS {:x} UDCCS {:x}\nSET {:x} {:x} ST {:x}\nserial {:x} {:x} WD {:x}\n\nUSB mode in {LOOK} s",
        first.unwrap_or(0),
        word(0xC000_0140),
        h92::chip::clock::cpu_hz() / 1_000_000,
        if ram { "SDRAM" } else { "other" },
        word(0xD000_0008),
        word(0xD110_0080),
        word(0xD110_03B0),
        word(0xD110_03B4),
        word(0xD110_03B8),
        word(0xC007_0008),
        word(0xC007_0010),
        word(0xD000_0028),
    );
    if let Some(step) = bootrom::last_step() {
        println!("The trial before the restart stopped at step {step}, and the watchdog ended it");
    }
    show(&mut h, &text);
    button(&mut h, LOOK);
    show(&mut h, &format!("2. Trial: 1b3f:8006 should\nbe on USB for {TRIAL} s"));
    sleep(Micros::from_millis(200));
    // The link would answer the computer in the BootROM's place
    h.usb.stop();
    let r = match h92::usb::rehearse_download_mode(TRIAL) {
        Ok(r) => r,
        Err(s) => {
            // The computer can read it too
            h.usb.connect();
            show(
                &mut h,
                &format!(
                    "3. Trial: STOPPED\nstep {} turns {}\nat {:x}\nfrom {:x}\n\nDisk in {STOPPED} s, or by a button",
                    s.progress >> 16,
                    s.progress & 0xFFFF,
                    s.at,
                    s.link
                ),
            );
            button(&mut h, STOPPED);
            h92::usb::restart_to_loader()
        }
    };
    let good = r.flags & CONFIGURED != 0;
    let [sys, udccs, set0, set1, status] = r.registers;
    let (next, wait) = match good {
        true => ("Real mode", NEXT),
        false => ("Disk", REPORT),
    };
    let text = format!(
        "3. Trial: {}\nUSB reset {} serial {} WD {:x}\nflags {:x}, was reset: {}\nSYS {sys:x} UDCCS {udccs:x}\nSET {set0:x} {set1:x} ST {status:x}\nturns {}\n\n{next} in {wait} s\nCheck mark: real mode now",
        if good { "the computer came" } else { "FAILED" },
        r.reset_done,
        r.serial_sends,
        r.watchdog,
        r.flags,
        r.was_reset,
        r.turns,
    );
    show(&mut h, &text);
    match button(&mut h, wait) {
        Some(Button::Ok) => {}
        None if good => {}
        _ => h92::usb::restart_to_loader(),
    }
    show(&mut h, "4. BootROM: 1b3f:8006\nuntil RESET, then power button");
    h92::usb::restart_to_download_mode()
}
