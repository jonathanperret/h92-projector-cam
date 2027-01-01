//! The way into the BootROM's USB mode from a program, with nothing left as the BootROM's own start leaves it.
use h92_app_tests::{Camera, SECOND, built, dump, elf, noise, stock_firmware};
use h92emu::cardimage;
use h92emu::image::patch_usb_unlock;
use h92emu::machine::Machine;
use h92emu::periph::sdc::Card;

const DISK: (u16, u16) = (0x1b3f, 0x8301);
const DOWNLOAD: (u16, u16) = (0x1b3f, 0x8006);
/// The button that `test-apps/src/bin/reachable.rs` leaves by
const LEFT: u32 = 7;
/// The BootROM's variables in the internal RAM
const VARIABLES: u32 = 0xF800_0000;

/// The stock firmware in its disk mode
fn disk() -> Camera {
    let mut m: Machine = stock_firmware();
    m.bus.per.uart.echo = false;
    patch_usb_unlock(&mut m.bus.per.flash.data).unwrap();
    m.bus.per.sdc.card = Some(Card::new(cardimage::with_files(&[]).unwrap()));
    m.power_button(true);
    let mut c = Camera { m };
    c.run(SECOND * 3 / 2);
    c.m.power_button(false);
    c.run(SECOND * 4);
    c.m.plug_in_computer();
    assert_eq!(c.m.enumerated(4.0).unwrap().id(), DISK);
    c
}
/// The handshake, then the first block of the flash's window
fn flash_header(c: &mut Camera) -> Vec<u8> {
    let command = |c: &mut Camera, start: &[u8], n: u32| {
        let mut w = b"USBC\x01\x02\x03\x04".to_vec();
        w.extend(n.to_le_bytes());
        w.extend([0x80, 0, 16]);
        w.extend(start);
        w.resize(29, 0);
        w.extend(b"GP");
        c.m.usb_out(2, &w, 1.0).unwrap();
        let d = c.m.usb_in(0x81, n as usize, 1.0).unwrap();
        assert_eq!(c.m.usb_in(0x81, 13, 1.0).unwrap()[..4], *b"USBS");
        d
    };
    let sum = command(c, &[0xF0, 0xF0, 1, 2, 3], 2);
    assert_eq!(sum, (0x4750u16 ^ 6).to_be_bytes());
    command(c, &[0xFF, 0x28, 0xB0, 0, 0, 0, 3, 0, 1], 512)
}
fn gone(c: &mut Camera, seconds: f64) {
    let gone = c.m.usb_until(seconds, |m| m.bus.per.usb.host.device.is_none());
    assert!(gone.unwrap(), "it stays");
}

/// The internal RAM as it is on the camera in disk mode after a cold start: the BootROM's first values, its last message, zeros
fn as_on_the_camera() -> Vec<u8> {
    let mut d = dump("bootrom.bin")[0x4910..][..0xE8].to_vec();
    d.extend(b"Remap = 0x00000000\r\n\0\n\0\n\0E\r\n");
    d.resize(0xA04, 0);
    d
}
/// Leaves by the button of the stand-in program. `milliseconds`: how long the controller has no clock once its
/// transceiver is on
fn jump(ram: Vec<u8>, milliseconds: u64) {
    let app = std::fs::read(built("test-apps", "--bin", "reachable")).unwrap();
    let mut c = disk();
    let flash = c.m.bus.per.flash.data.clone();
    c.m.take_over(&app).unwrap();
    gone(&mut c, 3.0);
    c.m.enumerated(3.0).unwrap();
    c.m.bus.poke(VARIABLES, &ram);
    c.m.bus.per.usb.transceiver_start = 144_000 * milliseconds;
    c.m.hold(Some(LEFT));
    gone(&mut c, 3.0);
    assert_eq!(c.m.enumerated(5.0).unwrap().id(), DOWNLOAD);
    c.m.hold(None);
    assert!(flash_header(&mut c) == flash[..512]);
    // It stays: no watchdog, and no new look at the flash
    c.run(SECOND * 5);
    assert!(flash_header(&mut c) == flash[..512]);
    assert!(c.m.bus.per.flash.data == flash);
}
#[test]
fn jump_with_the_internal_ram_of_the_camera() {
    jump(as_on_the_camera(), 0)
}
#[test]
fn jump_with_another_internal_ram() {
    jump(noise(0x1000, 7), 0)
}
#[test]
fn jump_with_a_slow_transceiver() {
    jump(as_on_the_camera(), 5)
}

/// `examples/download_mode.rs` with a computer: the trial, its report, then the real mode.
#[test]
fn trial_then_the_real_mode() {
    let mut c = disk();
    println!("words that the stock firmware has changed: {:?}", {
        let d = c.m.bus.peek(VARIABLES + 0x1F0, 0x810);
        d.chunks(4).filter(|w| **w != [0; 4]).count()
    });
    let flash = c.m.bus.per.flash.data.clone();
    c.m.take_over(&elf("download_mode")).unwrap();
    gone(&mut c, 3.0);
    // The link of every app comes first
    let bootrom = |m: &Machine| m.bus.per.usb.host.device.as_ref().is_some_and(|d| d.id() == DOWNLOAD);
    assert!(c.m.usb_until(15.0, bootrom).unwrap());
    assert!(flash_header(&mut c) == flash[..512]);
    gone(&mut c, 25.0);
    let text = c.until_said(SECOND * 5, "real mode now");
    println!("{text}");
    assert!(text.contains("the computer came") && text.contains("USB reset true serial true WD 0"));
    c.run(SECOND);
    // The report could not be seen with the serial port on
    let writes = c.m.bus.log.entries.iter();
    let writes = writes.filter(|((a, write, ..), _)| *write && *a == 0xC007_0008);
    let last = writes.max_by_key(|(_, e)| e.first_step).unwrap().1;
    assert_eq!(last.values, [0]);
    let before = c.m.bus.screen.rgb();
    assert!(before.iter().any(|v| *v != 0), "the screen is black");
    assert_eq!(c.m.enumerated(15.0).unwrap().id(), DOWNLOAD);
    assert!(flash_header(&mut c) == flash[..512]);
    c.run(SECOND * 5);
    assert!(flash_header(&mut c) == flash[..512]);
    assert!(c.m.bus.per.flash.data == flash);
}

/// Without a computer the trial fails, says so, and the disk comes back.
#[test]
fn a_failed_trial() {
    let mut c = disk();
    c.m.take_over(&elf("download_mode")).unwrap();
    // A charger from now on
    c.m.bus.per.usb.computer = false;
    let text = c.until_said(SECOND * 40, "real mode now");
    assert!(text.contains("FAILED"), "{text}");
    c.m.bus.per.usb.computer = true;
    // Any button but the check mark: the disk at once
    c.m.hold(Some(LEFT));
    c.run(SECOND / 2);
    c.m.hold(None);
    assert_eq!(c.m.enumerated(20.0).unwrap().id(), DISK);
}

/// The controller has no clock for longer than the BootROM waits: the trial ends by itself, says where, and the disk comes back.
#[test]
fn a_trial_that_stops() {
    let mut c = disk();
    c.m.take_over(&elf("download_mode")).unwrap();
    c.m.bus.per.usb.transceiver_start = 144_000 * 1_000_000;
    let text = c.until_said(SECOND * 40, "or by a button");
    println!("{text}");
    assert!(text.contains("STOPPED") && text.contains("step 9 "), "{text}");
    c.m.bus.per.usb.transceiver_start = 0;
    // This one waits for the end of the report
    c.run(SECOND * 9);
    assert_eq!(c.m.enumerated(20.0).unwrap().id(), DISK);
}
