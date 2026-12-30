//! The SDK's own loader over USB, with `tools/run_app.py` itself at the other end: a flash without the stock firmware, one app after
//! the other, and what can go wrong on the way.
use h92_app_tests::{Camera, SECOND, built_mute, dump, elf, stock_firmware};
use h92emu::cardimage;
use h92emu::computer::{Device, Failure};
use h92emu::image::patch_usb_unlock;
use h92emu::machine::{Machine, Stop};
use h92emu::periph::sdc::Card;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

const APP: &str = "H92 projector camera";
const LOADER: &str = "H92 loader";
const DISK: (u16, u16) = (0x1b3f, 0x8301);
const DOWNLOAD: (u16, u16) = (0x1b3f, 0x8006);
/// Key codes of the stock firmware
const LEFT: u32 = 7;
const RIGHT: u32 = 8;
const OK: u32 = 1;
/// Endpoints of the serial port
const IN: u8 = 0x81;
const OUT: u8 = 2;

fn top() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn read(path: PathBuf) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

/// The whole flash with nothing but a firmware of ours, as `image.py image` makes it. That firmware is a stand-in: see
/// `test-apps/src/bin/reachable.rs`.
fn alone() -> Vec<u8> {
    static IMAGE: OnceLock<Vec<u8>> = OnceLock::new();
    let make = || {
        let out = top().join("sdk/target/reachable.bin");
        let mut python = Command::new("python3");
        for (key, _) in std::env::vars() {
            if key.starts_with("CARGO") || key.starts_with("RUSTUP_TOOLCHAIN") || key.starts_with("RUSTC") {
                python.env_remove(key);
            }
        }
        let elf = built_mute("test-apps", "--bin", "reachable");
        let done = python
            .arg(top().join("sdk/image.py"))
            .arg("image")
            .args([&elf, &out])
            .status()
            .unwrap();
        assert!(done.success());
        read(out)
    };
    IMAGE.get_or_init(make).clone()
}

fn product(d: &Device) -> &str {
    d.strings[1].as_deref().unwrap_or("?")
}
/// The next device after the one that is there has gone
fn next(c: &mut Camera) -> Device {
    let gone = c.m.usb_until(3.0, |m| m.bus.per.usb.host.device.is_none());
    assert!(gone.unwrap(), "it stays");
    c.m.enumerated(8.0).unwrap()
}
/// Switched on with this flash and a cable to a computer
fn switched_on(flash: Vec<u8>) -> Camera {
    let mut m = Machine::from_reset(dump("bootrom.bin"), flash);
    m.bus.per.uart.echo = false;
    m.power_key(true);
    m.plug_in_computer();
    let mut c = Camera { m };
    c.run(SECOND);
    c.m.power_key(false);
    assert_eq!(product(&c.m.enumerated(3.0).unwrap()), APP);
    c
}
/// The port opened at 1200 bauds, and closed
fn touch(c: &mut Camera) {
    c.m.control_out([0x21, 0x22, 3, 0, 0, 0], &[]).unwrap();
    c.m.control_out([0x21, 0x20, 0, 0, 0, 0], &[0xb0, 4, 0, 0, 0, 0, 8])
        .unwrap();
    c.m.control_out([0x21, 0x22, 2, 0, 0, 0], &[]).unwrap();
}
fn touch_to_loader(c: &mut Camera) {
    touch(c);
    assert_eq!(product(&next(c)), LOADER);
}
/// The loader, on a camera whose flash holds nothing but the stand-in
fn in_loader() -> Camera {
    let mut c = switched_on(alone());
    touch_to_loader(&mut c);
    c
}
fn press(c: &mut Camera, key: u32) {
    c.m.hold(Some(key));
    c.run(SECOND / 10);
    c.m.hold(None);
    c.run(SECOND / 10);
}

/// Runs `tools/run_app.py` on the computer, its serial port joined to the camera's. It is killed once the camera has got `most`
/// bytes. Whether it says that all went well, and what it printed.
fn run_app(c: &mut Camera, args: &[&str], most: usize) -> (bool, String) {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    // Short: the path of a socket has 104 bytes at most
    let name = format!("h92-{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed));
    let path = std::env::temp_dir().join(name);
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut python = Command::new("python3")
        .arg("-Bu")
        .arg(top().join("tools/run_app.py"))
        .args(args)
        .env("H92_PORT", &path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut port, mut sent) = (None, 0);
    while python.try_wait().unwrap().is_none() {
        if port.is_none() {
            port = listener.accept().ok().map(|(p, _)| p);
            if let Some(p) = &port {
                p.set_nonblocking(true).unwrap();
            }
        }
        if c.m.bus.per.usb.host.device.is_none() {
            // The camera has gone, so the port has
            port = None;
        }
        let Some(p) = &mut port else {
            c.run(SECOND / 1000);
            continue;
        };
        let mut d = [0; 4096];
        match p.read(&mut d) {
            Ok(0) => c.run(SECOND / 1000),
            Ok(n) => {
                sent += n;
                if sent > most {
                    python.kill().unwrap();
                }
                let _ = c.m.usb_out(OUT, &d[..n], 1.0);
            }
            Err(e) => assert_eq!(e.kind(), ErrorKind::WouldBlock),
        }
        match c.m.usb_in(IN, 64, 0.001) {
            Ok(d) => drop(p.write_all(&d)),
            Err(e) => assert!(matches!(e, Failure::Timeout | Failure::Gone), "{e:?}"),
        }
    }
    let _ = std::fs::remove_file(path);
    let done = python.wait_with_output().unwrap();
    let text = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(text).unwrap())
}
/// Sends an app with `run_app.py`, which must succeed.
fn load(c: &mut Camera, app: PathBuf) {
    let (good, text) = run_app(c, &[app.to_str().unwrap()], usize::MAX);
    assert!(good && text.contains("CRC right"), "{text}");
}
fn example(name: &str) -> PathBuf {
    elf(name, true);
    top().join(format!("sdk/target/mute/armv4t-none-eabi/release/examples/{name}"))
}

/// A question of `loader.rs`
fn question(op: u8, a: u32, b: u32, data: Option<&[u8]>) -> Vec<u8> {
    let mut q = b"H92>".to_vec();
    q.extend([op, 1, 0, 0]);
    q.extend(a.to_le_bytes());
    q.extend(b.to_le_bytes());
    q.extend(crc32(&q).to_le_bytes());
    if let Some(d) = data {
        q.extend(d);
        q.extend(crc32(d).to_le_bytes());
    }
    q
}
fn crc32(d: &[u8]) -> u32 {
    !d.iter().fold(!0, |c, b| {
        (0..8).fold(c ^ *b as u32, |c, _| c >> 1 ^ 0xEDB8_8320 & (c & 1).wrapping_neg())
    })
}
/// State and value of the answer
fn ask(c: &mut Camera, q: &[u8]) -> Option<(u8, u32)> {
    c.m.usb_out(OUT, q, 1.0).unwrap();
    let a = c.m.usb_in(IN, 16, 0.5).ok()?;
    assert_eq!((a.len(), &a[..4]), (16, &b"H92<"[..]));
    Some((a[4], u32::from_le_bytes(a[8..12].try_into().unwrap())))
}

/// The whole way: from the reset with our own flash, two apps one after the other, and back to the program of the flash.
#[test]
fn one_app_after_the_other() {
    let flash = alone();
    let mut c = switched_on(flash.clone());
    c.run(SECOND);
    let said = c.said();
    assert!(said.contains("home: from flash 1, returned None"), "{said}");
    assert!(said.contains("home: connected true"), "{said}");
    touch_to_loader(&mut c);
    assert!(c.m.bus.screen.rgb().iter().any(|v| *v != 0), "the screen is black");

    load(&mut c, example("usb_serial"));
    assert_eq!(product(&next(&mut c)), APP);
    c.m.usb_out(OUT, b"abc", 0.5).unwrap();
    let mut echo = vec![];
    while let Ok(d) = c.m.usb_in(IN, 256, 0.2) {
        echo.extend(d);
    }
    assert!(echo.ends_with(b"ABC"), "{echo:?}");
    touch_to_loader(&mut c);

    // One that shows pictures of the sensor, by DMA into its heap, when the touch comes
    c.m.bus.per.uart.out.clear();
    load(&mut c, built_mute("test-apps", "--bin", "sensor_on"));
    assert_eq!(product(&next(&mut c)), APP);
    c.run(SECOND);
    assert!(c.said().contains("sensor: on"), "{}", c.said());
    touch_to_loader(&mut c);

    // One that ends: the program of the flash comes back, without the flash
    c.m.bus.per.uart.out.clear();
    load(&mut c, built_mute("test-apps", "--bin", "ends"));
    c.run(2 * SECOND);
    assert!(c.said().contains("app: true, home true"), "{}", c.said());
    press(&mut c, OK);
    assert_eq!(product(&c.m.enumerated(5.0).unwrap()), APP);
    c.run(SECOND / 2);
    assert!(c.said().contains("returned Some(0)"), "{}", c.said());
    touch_to_loader(&mut c);
    assert!(c.m.bus.per.flash.data == flash && c.m.bus.per.flash.erases == 0);
}

#[test]
fn an_interrupted_transfer() {
    let mut c = in_loader();
    let app = example("usb_serial");
    let name = app.to_str().unwrap();
    // The program on the computer dies, in the middle of a question
    for most in [10, 9_000, 30_000] {
        let (good, _) = run_app(&mut c, &[name], most);
        assert!(!good);
    }
    // The cable is pulled out, and put in again
    let q = question(b'P', 0, 4096, Some(&[1; 4096]));
    c.m.usb_out(OUT, &q[..1000], 1.0).unwrap();
    c.m.bus.per.usb.computer = false;
    c.m.bus.per.sys.power = 0;
    c.run(SECOND);
    c.m.plug_in_computer();
    assert_eq!(product(&c.m.enumerated(3.0).unwrap()), LOADER);
    load(&mut c, app);
    assert_eq!(product(&next(&mut c)), APP);
}

#[test]
fn a_wrong_crc_starts_nothing() {
    let mut c = in_loader();
    let data = [0x5A; 100];
    assert_eq!(ask(&mut c, &question(b'B', 100, 0, None)), Some((1, 100)));
    let mut bad = question(b'P', 0, 100, Some(&data));
    bad[50] ^= 1;
    assert_eq!(ask(&mut c, &bad), Some((2, 0)));
    assert_eq!(ask(&mut c, &question(b'P', 0, 100, Some(&data))), Some((1, 100)));
    // Of the whole image
    let right = crc32(&data);
    assert_eq!(ask(&mut c, &question(b'G', 0, right ^ 1, None)), Some((2, right)));
    // A damaged question has no answer; half of one is forgotten
    let mut bad = question(b'I', 0, 0, None);
    bad[9] ^= 1;
    assert_eq!(ask(&mut c, &bad), None);
    assert_eq!(ask(&mut c, &question(b'P', 0, 4096, Some(&[1; 4096]))[..1000]), None);
    c.run(SECOND);
    let room = ask(&mut c, &question(b'I', 0, 0, None)).unwrap();
    assert!(room.0 == 1 && room.1 > 0x40_0000, "{room:x?}");
    assert_eq!(ask(&mut c, &question(b'B', 0x50_0001, 0, None)), Some((3, 0x50_0000)));
    assert!(c.m.bus.per.usb.host.device.is_some(), "the loader has gone");
    load(&mut c, example("usb_serial"));
    assert_eq!(product(&next(&mut c)), APP);
}

/// `run_app.py` sends nothing of an app that is not muted, unless told so; `--look` only looks.
#[test]
fn only_muted_apps() {
    let mut c = in_loader();
    elf("usb_serial", false);
    let loud = top().join("sdk/target/armv4t-none-eabi/release/examples/usb_serial");
    let loud = loud.to_str().unwrap();
    let (good, text) = run_app(&mut c, &[loud], usize::MAX);
    assert!(!good && text.contains("may make a sound"), "{text}");
    let (good, text) = run_app(&mut c, &[loud, "--sound", "--look"], usize::MAX);
    assert!(good && text.contains("nothing sent"), "{text}");
    assert_eq!(product(c.m.bus.per.usb.host.device.as_ref().unwrap()), LOADER);
    let (good, text) = run_app(&mut c, &[loud, "--sound"], usize::MAX);
    assert!(good, "{text}");
    assert_eq!(product(&next(&mut c)), APP);
}

/// The power key ends the loader, and so does a cable that stays out.
#[test]
fn ways_out_of_the_loader() {
    let mut c = in_loader();
    c.m.bus.per.uart.out.clear();
    c.m.power_key(true);
    c.run(SECOND / 5);
    c.m.power_key(false);
    assert_eq!(product(&next(&mut c)), APP);
    assert!(c.said().contains("returned Some(0)"), "{}", c.said());
    touch_to_loader(&mut c);
    c.m.bus.per.uart.out.clear();
    c.m.bus.per.usb.computer = false;
    c.m.bus.per.sys.power = 0;
    c.run(SECOND * 9);
    assert_eq!(c.said(), "");
    c.run(SECOND * 2);
    assert!(c.said().contains("returned Some(0)"), "{}", c.said());
}

/// Lending the card takes the serial port's place, and gives it back, as often as one likes.
#[test]
fn the_card_in_between() {
    let mut c = switched_on(alone());
    c.m.bus.per.sdc.card = Some(Card::new(cardimage::with_files(&[]).unwrap()));
    for _ in 0..3 {
        press(&mut c, OK);
        let d = c.m.enumerated(3.0).unwrap();
        // Mass storage
        assert_eq!(d.configuration[9 + 5], 8, "{d:x?}");
        c.m.hold(Some(RIGHT));
        assert_eq!(product(&next(&mut c)), APP);
        c.m.hold(None);
        c.run(SECOND / 5);
        assert!(c.said().ends_with("home: connected true\n"), "{}", c.said());
    }
    touch_to_loader(&mut c);
}

/// What the BootROM's mode answers: its handshake, then 512 bytes of the flash's window
fn header_through_the_bootrom(c: &mut Camera) -> Vec<u8> {
    let command = |c: &mut Camera, start: &[u8], n: u32| {
        let mut w = b"USBC\x01\x02\x03\x04".to_vec();
        w.extend(n.to_le_bytes());
        w.extend([0x80, 0, 16]);
        w.extend(start);
        w.resize(29, 0);
        w.extend(b"GP");
        c.m.usb_out(2, &w, 1.0).unwrap();
        let d = c.m.usb_in(IN, n as usize, 1.0).unwrap();
        assert_eq!(c.m.usb_in(IN, 13, 1.0).unwrap()[..4], *b"USBS");
        d
    };
    let sum = command(c, &[0xF0, 0xF0, 1, 2, 3], 2);
    assert_eq!(sum, (0x4750u16 ^ 6).to_be_bytes());
    command(c, &[0xFF, 0x28, 0xB0, 0, 0, 0, 3, 0, 1], 512)
}
#[test]
fn the_download_mode() {
    // From the loader, by the computer
    let flash = alone();
    let mut c = in_loader();
    let (good, text) = run_app(&mut c, &["--download-mode"], usize::MAX);
    assert!(good, "{text}");
    if c.m.bus.per.usb.host.device.as_ref().is_some_and(|d| d.id() != DOWNLOAD) {
        next(&mut c);
    }
    assert_eq!(c.m.enumerated(5.0).unwrap().id(), DOWNLOAD);
    assert!(header_through_the_bootrom(&mut c) == flash[..512]);
    // It stays: no watchdog
    c.run(SECOND * 5);
    assert!(header_through_the_bootrom(&mut c) == flash[..512]);
    assert!(c.m.bus.per.flash.data == flash);
    // From a program
    let mut c = switched_on(alone());
    c.m.hold(Some(LEFT));
    assert_eq!(next(&mut c).id(), DOWNLOAD);
    assert!(header_through_the_bootrom(&mut c) == flash[..512]);
}

/// The touch looks at what the flash really holds. The stock firmware as it is sold takes no app, and one that is not whole must
/// not run: the SDK's loader comes. So it does with an empty flash.
#[test]
fn what_the_flash_holds() {
    let after = |change: fn(&mut Vec<u8>)| {
        let mut m = stock_firmware();
        m.bus.per.uart.echo = false;
        change(&mut m.bus.per.flash.data);
        m.bus.per.sdc.card = Some(Card::new(cardimage::with_files(&[]).unwrap()));
        m.start_app(&read(example("usb_serial"))).unwrap();
        m.power_key(false);
        m.plug_in_computer();
        let mut c = Camera { m };
        c.m.enumerated(3.0).unwrap();
        touch(&mut c);
        let gone = c.m.usb_until(3.0, |m| m.bus.per.usb.host.device.is_none());
        assert!(gone.unwrap());
        c.m.enumerated(12.0).unwrap()
    };
    assert_eq!(product(&after(|_| {})), LOADER);
    assert_eq!(after(|f| patch_usb_unlock(f).unwrap()).id(), DISK);
    let damaged = |f: &mut Vec<u8>| {
        patch_usb_unlock(f).unwrap();
        f[0x9_0000] ^= 1;
    };
    assert_eq!(product(&after(damaged)), LOADER);
    assert_eq!(product(&after(|f| f.fill(0xFF))), LOADER);
}

/// The loader of the SDK beside a stock firmware that would do, for its trial on the camera
#[test]
fn asked_for_by_name() {
    let mut m = stock_firmware();
    m.bus.per.uart.echo = false;
    patch_usb_unlock(&mut m.bus.per.flash.data).unwrap();
    m.start_app(&read(example("usb_serial"))).unwrap();
    m.power_key(false);
    m.plug_in_computer();
    let mut c = Camera { m };
    assert_eq!(product(&c.m.enumerated(3.0).unwrap()), APP);
    press(&mut c, OK);
    assert_eq!(product(&c.m.enumerated(3.0).unwrap()), LOADER);
    load(&mut c, example("usb_serial"));
    assert_eq!(product(&next(&mut c)), APP);
}

/// A program that has panicked still makes way for the next one.
#[test]
fn after_a_panic() {
    let mut c = in_loader();
    load(&mut c, built_mute("test-apps", "--bin", "panics"));
    assert_eq!(product(&next(&mut c)), APP);
    c.run(SECOND);
    let text = String::from_utf8_lossy(&c.m.usb_in(IN, 4096, 0.5).unwrap()).into_owned();
    assert!(text.contains("on purpose"), "{text}");
    touch_to_loader(&mut c);
    assert_eq!(c.m.run_for(0.1), Stop::Limit);
}
