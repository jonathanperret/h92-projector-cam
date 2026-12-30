//! The rescue program, with `tools/rescue.py` and `tools/run_app.py` themselves at the other end of the cable. Only the emulator's copy
//! of the flash is written.
use h92_app_tests::{Camera, SECOND, built, dump, elf, stock_firmware};
use h92emu::computer::{Device, Failure};
use h92emu::machine::{Machine, Stop};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

#[path = "common/flash.rs"]
mod flash;
use flash::{SLOTS, crc32, firmware, made_as, target};

const RESCUE: &str = "H92 rescue";
const APP: &str = "H92 projector camera";
const PLACE: usize = 0x7D_C000;
const SETTINGS: usize = 0x70_0000;

fn top() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
/// A small stand-in for our firmware, which has the serial port on USB
fn version() -> PathBuf {
    built("test-apps", "--bin", "reachable")
}
/// The whole flash with the stand-in in both slots
fn ours() -> Vec<u8> {
    static IMAGE: OnceLock<Vec<u8>> = OnceLock::new();
    IMAGE
        .get_or_init(|| made_as("rescue-image", "image", &[], Some(version())))
        .clone()
}
fn update() -> String {
    static FILE: OnceLock<()> = OnceLock::new();
    let path = target("../rescue-update.upd");
    // As `image.py update`, which wants the version of our firmware
    FILE.get_or_init(|| {
        let slot = &ours()[SLOTS[0]..];
        let length = u32::from_le_bytes(slot[12..16].try_into().unwrap());
        let mut f = b"H92U\x01\0\0\0H92\0\0\0\0\0a test\0\0\0\0\0\0\0\0\0\0".to_vec();
        f.extend(length.to_le_bytes());
        f.extend(&slot[16..20]);
        f.resize(60, 0);
        f.extend(crc32(&f).to_le_bytes());
        f.extend(&slot[0x100..][..length as usize]);
        std::fs::write(&path, f).unwrap();
    });
    path.to_str().unwrap().into()
}
/// The program from RAM, as the coordinator's trial does, on a camera with this flash and a cable to a computer
fn running(flash: Vec<u8>) -> Camera {
    let app = std::fs::read(built("rescue", "--bin", "rescue")).unwrap();
    let mut m = Machine::app(dump("bootrom.bin"), flash, &app).unwrap();
    m.bus.per.uart.echo = false;
    m.bus.per.flash.timed = true;
    m.power_key(false);
    m.plug_in_computer();
    let mut c = Camera { m };
    assert_eq!(product(&c.m.enumerated(2.0).unwrap()), RESCUE);
    c
}
fn product(d: &Device) -> &str {
    d.strings[1].as_deref().unwrap_or("?")
}
/// The next device after the one that is there has gone
fn next(c: &mut Camera) -> Device {
    let gone = c.m.usb_until(3.0, |m| m.bus.per.usb.host.device.is_none());
    assert!(gone.unwrap(), "it stays");
    c.m.enumerated(12.0).unwrap()
}

/// One request of the program on the computer, if there is one: `Test` in `tools/usb_link.py`
fn serve(c: &mut Camera, s: &mut UnixStream) -> bool {
    let mut setup = [0; 8];
    match s.read(&mut setup) {
        Ok(8) => {}
        Ok(_) => return false,
        // The tool was stopped before it read an answer: Linux says so, macOS gives an end of file
        Err(e) if e.kind() == ErrorKind::ConnectionReset => return false,
        Err(e) => {
            assert_eq!(e.kind(), ErrorKind::WouldBlock);
            return false;
        }
    }
    s.set_nonblocking(false).unwrap();
    // The link has the last interface of an app
    let Some(device) = c.m.bus.per.usb.host.device.clone() else {
        let _ = s.write_all(&[2, 0, 0, 0, 0]);
        s.set_nonblocking(true).unwrap();
        return true;
    };
    setup[4] = interface(&device);
    let outcome = if setup[0] & 0x80 != 0 {
        c.m.control_in(setup)
    } else {
        let mut d = vec![0; u16::from_le_bytes([setup[6], setup[7]]) as usize];
        s.read_exact(&mut d).unwrap();
        c.m.control_out(setup[..6].try_into().unwrap(), &d)
    };
    let (state, d) = match outcome {
        Ok(d) => (0, d),
        Err(Failure::Stall) => (1, vec![]),
        Err(e) => {
            println!("request {setup:x?}: {e:?}");
            (2, vec![])
        }
    };
    // The program may have been killed
    let _ = s.write_all(&[&[state], &(d.len() as u32).to_le_bytes()[..], &d].concat());
    s.set_nonblocking(true).unwrap();
    true
}
fn interface(d: &Device) -> u8 {
    let c = &d.configuration;
    let mut at = 0;
    while c[at + 1] != 4 || c[at + 5..at + 7] != [0xff, 0x92] {
        at += c[at] as usize;
    }
    c[at + 2]
}
/// Runs a tool until it ends, or until `stop`, which is given the number of requests so far; whether it says that all went well, and what it printed.
fn tool_until(c: &mut Camera, args: &[&str], stop: impl Fn(&Machine, usize) -> bool) -> (bool, String) {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let name = format!("h92r-{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed));
    let path = std::env::temp_dir().join(name);
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut python = Command::new("python3")
        .arg("-Bu")
        .arg(top().join("tools").join(args[0]))
        .args(&args[1..])
        .env("H92_LINK", &path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut port, mut served): (Option<UnixStream>, _) = (None, 0);
    while python.try_wait().unwrap().is_none() {
        if stop(&c.m, served) {
            python.kill().unwrap();
        }
        match &mut port {
            Some(p) => match serve(c, p) {
                true => served += 1,
                false => c.run(SECOND / 1000),
            },
            None => {
                port = listener.accept().ok().map(|(p, _)| p);
                if let Some(p) = &port {
                    p.set_nonblocking(true).unwrap();
                }
            }
        }
    }
    let _ = std::fs::remove_file(path);
    let done = python.wait_with_output().unwrap();
    let text = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(text).unwrap())
}
fn tool(c: &mut Camera, args: &[&str]) -> (bool, String) {
    let r = tool_until(c, args, |_, _| false);
    println!("{args:?}\n{}", r.1);
    r
}
/// `tools/rescue.py`, which must succeed
fn rescue(c: &mut Camera, args: &[&str]) -> String {
    let (good, text) = tool(c, &[&["rescue.py"], args].concat());
    assert!(good, "{text}");
    text
}
/// The same, which must not
fn refused(c: &mut Camera, args: &[&str]) -> String {
    let (good, text) = tool(c, &[&["rescue.py"], args].concat());
    assert!(!good, "{text}");
    text
}
fn example(name: &str) -> String {
    elf(name);
    let path = top().join(format!("sdk/target/armv4t-none-eabi/release/examples/{name}"));
    path.to_str().unwrap().into()
}
/// Nothing was sent to the flash that changes it, nor anything unknown.
fn untouched(c: &Camera, before: &[u8]) {
    let f = &c.m.bus.per.flash;
    assert_eq!((f.erases, f.programs, f.unknown.as_slice()), (0, 0, &[][..]));
    assert!(f.data == before);
}

/// The trial from RAM on a camera with the stock firmware: it reads everything, writes nothing, takes apps, and goes back.
#[test]
fn beside_the_stock_firmware() {
    let mut stock = dump("flash.bin");
    h92emu::image::patch_usb_unlock(&mut stock).unwrap();
    let c = &mut running(stock.clone());
    let text = rescue(c, &["status"]);
    assert!(text.contains("not laid out for our firmware") && text.contains("not in the flash"));
    assert!(c.m.bus.screen.rgb().iter().any(|v| *v != 0), "the screen is black");
    std::fs::write(target("rescue.ppm"), c.m.bus.screen.ppm()).unwrap();
    let file = target("../rescue-saved.bin");
    let _ = std::fs::remove_file(&file);
    rescue(c, &["save", file.to_str().unwrap()]);
    assert!(std::fs::read(&file).unwrap() == stock);
    for change in [&["write", &update()][..], &["first", "2"], &["blank-settings"]] {
        assert!(refused(c, change).contains("nothing was written"));
    }
    // The tool asks first; the program refuses by itself too
    let d = c.m.bus.per.usb.host.device.clone().unwrap();
    assert!(c.m.control_out([0x41, 0x51, 0, 0, interface(&d), 0], &[]).is_err());
    untouched(c, &stock);
    // By itself, some time after the last request; and not while there are requests
    c.m.bus.per.sdc.card = Some(h92emu::periph::sdc::Card::new(
        h92emu::cardimage::with_files(&[]).unwrap(),
    ));
    rescue(c, &["disk", "--after", "3"]);
    for _ in 0..3 {
        c.run(2 * SECOND);
        rescue(c, &["status"]);
    }
    let disk = |m: &Machine| {
        m.bus
            .per
            .usb
            .host
            .device
            .as_ref()
            .is_some_and(|d| d.id() == (0x1b3f, 0x8301))
    };
    assert!(c.m.usb_until(15.0, disk).unwrap());
    untouched(c, &stock);
}

#[test]
fn a_new_version() {
    // Neither can start, and the settings are odd
    let mut flash = ours();
    for slot in SLOTS {
        flash[slot + 0x1000] ^= 1;
    }
    flash[SETTINGS..SETTINGS + 0x2000].fill(0x11);
    let c = &mut running(flash.clone());
    let text = rescue(c, &["status"]);
    assert!(text.matches("DAMAGED").count() == 2 && text.contains("no version can start"));
    assert!(refused(c, &["first", "1"]).contains("both versions must be whole"));
    untouched(c, &flash);
    let text = rescue(c, &["write", &update()]);
    assert!(
        text.contains("written, and read back") && text.contains("slot 1: version 3, whole"),
        "{text}"
    );
    let text = rescue(c, &["write", &update()]);
    assert!(
        text.contains("slot 2: version 4, whole") && text.contains("slot 1: version 3, whole"),
        "{text}"
    );
    let text = rescue(c, &["first", "1"]);
    assert!(
        text.contains("slot 1: version 5, whole") && text.contains("starts"),
        "{text}"
    );
    rescue(c, &["blank-settings"]);
    // Only the slots and the settings have changed
    let now = &c.m.bus.per.flash;
    assert!(now.data[..SLOTS[0]] == flash[..SLOTS[0]] && now.data[SETTINGS + 0x2000..] == flash[SETTINGS + 0x2000..]);
    assert!(now.data[SETTINGS..SETTINGS + 0x2000].iter().all(|b| *b == 0xFF));
    assert_eq!(
        (now.unknown.as_slice(), now.too_early, now.window_too_early),
        (&[][..], 0, 0)
    );
    // The stage starts it
    rescue(c, &["restart"]);
    while c.m.run_for(0.01) == Stop::Limit {}
    c.m.restart();
    c.m.plug_in_computer();
    assert_eq!(product(&c.m.enumerated(5.0).unwrap()), APP);
}

/// The power fails at any moment of the writing, or the program on the computer dies: then again.
#[test]
fn writing_cut_short() {
    let mut flash = ours();
    flash[SLOTS[0] + 0x1000] ^= 1;
    let file = update();
    // Erases and pages, of which the version has some dozens and hundreds
    for (erases, programs) in [(1, 0), (1, 1), (2, 20), (5, 70), (9, 0)] {
        let c = &mut running(flash.clone());
        let (good, _) = tool_until(c, &["rescue.py", "write", &file], |m, _| {
            let f = &m.bus.per.flash;
            f.erases >= erases && f.programs >= programs
        });
        assert!(!good);
        // The power goes now
        let cut = c.m.bus.per.flash.data.clone();
        assert!(cut[SLOTS[1]..] == flash[SLOTS[1]..], "the other version has changed");
        // The version that is whole starts
        let mut m = Machine::from_reset(dump("bootrom.bin"), cut.clone());
        m.bus.per.uart.echo = false;
        m.power_key(true);
        m.plug_in_computer();
        assert_eq!(product(&m.enumerated(5.0).unwrap()), APP);
        let c = &mut running(cut);
        rescue(c, &["write", &file]);
    }
    // Without a power cut the camera finishes by itself
    let c = &mut running(flash);
    tool_until(c, &["rescue.py", "write", &file], |m, _| m.bus.per.flash.erases > 2);
    c.run(20 * SECOND);
    assert!(rescue(c, &["status"]).contains("slot 1: version 3, whole"));
}

#[test]
fn files_that_are_refused() {
    let c = &mut running(ours());
    assert!(refused(c, &["disk"]).contains("does not hold the stock firmware"));
    let good = std::fs::read(update()).unwrap();
    let name = target("../rescue-bad.bin");
    let mut bad = good.clone();
    bad[5000] ^= 1;
    for (d, why) in [
        (bad, "damaged"),
        (good[..good.len() - 100].to_vec(), "cut short"),
        (vec![0; 5000], "no update"),
        (vec![], "no update"),
    ] {
        std::fs::write(&name, d).unwrap();
        let text = refused(c, &["write", name.to_str().unwrap()]);
        assert!(text.contains(why) && text.contains("Nothing sent"), "{text}");
    }
    untouched(c, &ours());
}

/// Every way out from the state in which it runs on the camera: in the place of the stock firmware's disk. That firmware starts anew
/// each time, and takes the program again.
#[test]
fn from_the_stock_disk_and_back() {
    let mut m = stock_firmware();
    h92emu::image::patch_usb_unlock(&mut m.bus.per.flash.data).unwrap();
    let flash = m.bus.per.flash.data.clone();
    m.bus.per.uart.echo = false;
    m.bus.per.sdc.card = Some(h92emu::periph::sdc::Card::new(
        h92emu::cardimage::with_files(&[]).unwrap(),
    ));
    m.power_key(true);
    assert_eq!(m.run_for(1.5), Stop::Limit);
    m.power_key(false);
    assert_eq!(m.run_for(4.0), Stop::Limit);
    m.plug_in_computer();
    let c = &mut Camera { m };
    let disk = |c: &mut Camera| {
        let there = |m: &Machine| {
            m.bus
                .per
                .usb
                .host
                .device
                .as_ref()
                .is_some_and(|d| d.id() == (0x1b3f, 0x8301))
        };
        assert!(c.m.usb_until(15.0, there).unwrap(), "no disk");
        c.run(SECOND);
    };
    disk(c);
    let program = std::fs::read(built("rescue", "--bin", "rescue")).unwrap();
    for way in ["disk", "disk after a time", "an app"] {
        c.m.take_over(&program).unwrap();
        assert_eq!(product(&next(c)), RESCUE);
        rescue(c, &["status"]);
        c.run(2 * SECOND);
        match way {
            "disk" => _ = rescue(c, &["disk"]),
            "an app" => {
                rescue(c, &["run", &example("usb_link")]);
                assert_eq!(product(&next(c)), APP);
                c.run(SECOND);
                assert!(tool(c, &["usb_link.py", "leave"]).0);
            }
            _ => _ = rescue(c, &["disk", "--after", "2"]),
        }
        disk(c);
    }
    untouched(c, &flash);
}

/// Apps come through the rescue program, and through the app before.
#[test]
fn apps() {
    let flash = ours();
    let c = &mut running(flash.clone());
    let app = example("usb_link");
    // The program on the computer dies at the beginning, and a cable is pulled out in the middle
    for most in [1, 5, 20] {
        let (good, _) = tool_until(c, &["rescue.py", "run", &app], |_, served| served == most);
        assert!(!good);
    }
    let half = [
        0x41,
        0x12,
        0,
        0,
        interface(c.m.bus.per.usb.host.device.as_ref().unwrap()),
        0,
    ];
    let whole = [&half[..], &4096u16.to_le_bytes()].concat();
    let d = vec![1; 4096];
    c.m.bus
        .per
        .usb
        .host
        .submit(0, h92emu::computer::Transfer::Control(whole.try_into().unwrap(), d));
    assert_eq!(c.m.run_for(0.001), Stop::Limit);
    c.m.bus.per.usb.computer = false;
    c.m.bus.per.sys.power = 0;
    c.run(SECOND);
    c.m.plug_in_computer();
    // It connects anew
    assert_eq!(product(&next(c)), RESCUE);
    // Two in a row, by the other tool too
    rescue(c, &["run", &app]);
    assert_eq!(product(&next(c)), APP);
    let (good, text) = tool(c, &["run_app.py", &app]);
    assert!(good, "{text}");
    assert_eq!(product(&next(c)), APP);
    c.run(SECOND / 5);
    assert!(refused(c, &["status"]).contains("an app answers"));
    untouched(c, &flash);
}

/// The computer resets the bus, and goes to sleep; without a cable it switches off after a while.
#[test]
fn the_cable() {
    let flash = ours();
    let c = &mut running(flash.clone());
    c.run(12 * SECOND);
    assert!(rescue(c, &["status"]).contains("whole"));
    c.m.bus.per.usb.computer = false;
    c.m.bus.per.sys.power = 0;
    c.run(50 * SECOND);
    c.m.plug_in_computer();
    // It connects anew
    assert_eq!(product(&next(c)), RESCUE);
    assert!(rescue(c, &["status"]).contains("whole"));
    untouched(c, &flash);
}

/// The record that `image.py` puts before the program, and that the program looks for
#[test]
fn it_knows_its_own_place() {
    let elf = std::fs::read(built("rescue", "--bin", "rescue")).unwrap();
    let app = h92emu::elf::App::new(&elf).unwrap();
    let end = app.segments.iter().map(|(at, d)| *at as usize + d.len()).max().unwrap();
    let mut program = vec![0; end.next_multiple_of(16)];
    for (at, d) in &app.segments {
        program[*at as usize..][..d.len()].copy_from_slice(d);
    }
    println!("{} bytes", program.len());
    assert!(program.len() <= 0x1_FF00 && app.entry == 0);
    let mut flash = ours();
    let mut r = b"H92R".to_vec();
    for w in [0, PLACE as u32 + 0x100, program.len() as u32, crc32(&program)] {
        r.extend(w.to_le_bytes());
    }
    r.extend(crc32(&r).to_le_bytes());
    flash[PLACE..PLACE + r.len()].copy_from_slice(&r);
    flash[PLACE + 0x100..][..program.len()].copy_from_slice(&program);
    let c = &mut running(flash);
    assert!(rescue(c, &["status"]).contains("whole in the flash"));
}

/// Our firmware twice, with the rescue program itself in its place
fn whole() -> Vec<u8> {
    static IMAGE: OnceLock<Vec<u8>> = OnceLock::new();
    let make = || {
        let out = target("../rescue-whole.bin");
        let (rescue, firmware) = (built("rescue", "--bin", "rescue"), firmware());
        let [rescue, firmware, to] = [&rescue, &firmware, &out].map(|f| f.to_str().unwrap());
        flash::tool(&["image", "--rescue", rescue, firmware, to]).unwrap();
        std::fs::read(out).unwrap()
    };
    IMAGE.get_or_init(make).clone()
}
/// From the reset, with the power key pressed for 1.5 s and perhaps another one held
fn switched_on(flash: Vec<u8>, key: Option<u32>, cable: bool) -> Camera {
    let mut m = Machine::from_reset(dump("bootrom.bin"), flash);
    m.bus.per.flash.set_identity(&dump("flash-identity.bin")).unwrap();
    m.bus.per.uart.echo = false;
    m.bus.per.flash.timed = true;
    m.power_key(true);
    m.hold(key);
    if cable {
        m.plug_in_computer();
    }
    Camera { m }
}
/// The names of all devices that the computer sees in this time
fn seen(c: &mut Camera, seconds: f64) -> Vec<String> {
    let mut names: Vec<String> = vec![];
    for _ in 0..(seconds * 1000.0) as u32 {
        assert_eq!(c.m.run_for(0.001), Stop::Limit);
        if let Some(d) = &c.m.bus.per.usb.host.device
            && names.last().is_none_or(|n| n != product(d))
        {
            names.push(product(d).into());
        }
    }
    names
}
const CHECK_MARK: u32 = 1;

/// The check mark held at plug-in: the computer sees no other device of ours before the rescue program, from the reset and while our
/// firmware runs.
#[test]
fn by_the_check_mark() {
    let flash = whole();
    let c = &mut switched_on(flash.clone(), Some(CHECK_MARK), true);
    assert_eq!(seen(c, 3.0), [RESCUE]);
    c.m.power_key(false);
    assert!(rescue(c, &["status"]).contains("whole in the flash"));
    untouched(c, &flash);

    let c = &mut switched_on(flash.clone(), None, false);
    assert_eq!(seen(c, 1.5), [""; 0]);
    c.m.power_key(false);
    c.run(5 * SECOND);
    c.m.hold(Some(CHECK_MARK));
    c.run(SECOND * 3 / 10);
    c.m.plug_in_computer();
    assert_eq!(seen(c, 5.0), [RESCUE]);
    c.m.hold(None);
    assert!(rescue(c, &["status"]).contains("whole in the flash"));
    untouched(c, &flash);
}

/// Neither version is whole: the first stage starts the rescue program, which writes one, and the camera starts from it.
#[test]
fn from_a_broken_flash() {
    let mut flash = whole();
    for slot in SLOTS {
        flash[slot + 0x1000] ^= 1;
    }
    let c = &mut switched_on(flash, None, true);
    assert_eq!(seen(c, 3.0), [RESCUE]);
    c.m.power_key(false);
    let text = rescue(c, &["write", &update()]);
    assert!(text.contains("written, and read back"), "{text}");
    rescue(c, &["restart"]);
    while c.m.run_for(0.01) == Stop::Limit {}
    c.m.restart();
    c.m.plug_in_computer();
    assert_eq!(product(&c.m.enumerated(5.0).unwrap()), APP);
}

/// Our firmware from the flash, without a cable, with one, and with one again; then an app over its link.
#[test]
fn the_link_of_our_firmware() {
    let flash = whole();
    let c = &mut switched_on(flash.clone(), None, false);
    assert_eq!(seen(c, 1.5), [""; 0]);
    c.m.power_key(false);
    c.run(5 * SECOND);
    assert!(c.m.bus.screen.rgb().iter().any(|v| *v != 0), "the screen is black");
    for _ in 0..2 {
        c.m.plug_in_computer();
        assert_eq!(seen(c, 3.0), [APP]);
        c.m.bus.per.usb.computer = false;
        c.m.bus.per.sys.power = 0;
        c.run(SECOND);
    }
    c.m.plug_in_computer();
    assert_eq!(seen(c, 3.0), [APP]);
    let (good, text) = tool(c, &["run_app.py", &example("usb_link")]);
    assert!(good, "{text}");
    assert_eq!(product(&next(c)), APP);
    c.run(SECOND / 5);
    untouched(c, &flash);
}

/// The trial before the installation, `image.py trial`: the rescue program from the flash, beside the stock firmware, which it does not
/// write over, and which it brings back.
#[test]
fn a_trial_beside_the_stock_firmware() {
    let mut stock = dump("flash.bin");
    h92emu::image::patch_usb_unlock(&mut stock).unwrap();
    let (old, new) = (target("../unlocked.bin"), target("../rescue-trial.bin"));
    std::fs::write(&old, stock).unwrap();
    let rescue_elf = built("rescue", "--bin", "rescue");
    let [helper, old, to] = [&rescue_elf, &old, &new].map(|f| f.to_str().unwrap());
    flash::tool(&["trial", "--rescue", helper, "--flash", old, to]).unwrap();
    let flash = std::fs::read(new).unwrap();
    let c = &mut switched_on(flash.clone(), Some(CHECK_MARK), true);
    assert_eq!(seen(c, 3.0), [RESCUE]);
    c.m.power_key(false);
    c.m.hold(None);
    let text = rescue(c, &["status"]);
    assert!(text.contains("whole in the flash") && text.contains("not laid out for our firmware"));
    assert!(refused(c, &["write", &update()]).contains("nothing was written"));
    c.m.bus.per.sdc.card = Some(h92emu::periph::sdc::Card::new(
        h92emu::cardimage::with_files(&[]).unwrap(),
    ));
    rescue(c, &["disk"]);
    assert_eq!(next(c).id(), (0x1b3f, 0x8301));
    untouched(c, &flash);
}
