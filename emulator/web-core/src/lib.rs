//! The emulator for a web page. The page (web/worker.js) copies files into buffers from `h92_alloc`, calls
//! `h92_power_on`, then `h92_run` again and again, and collects the picture, the log and the sound.
use h92emu::elf::App;
use h92emu::machine::{Machine, Stop};
use h92emu::periph::{adc::BUTTONS, pins, rtc, sdc::Card, CYCLES_PER_INSTRUCTION};
use h92emu::scene::{Picture, Scene};
use h92emu::{cardimage, debug};
use std::cell::RefCell;

/// The power button's code in the stock firmware; it has its own input
const POWER_BUTTON: u32 = 9;
/// The power input for the cable
const CABLE: u32 = 1 << 2;
/// How long the power button stays down when the camera is switched on, in seconds of the camera
const POWER_ON_PRESS: f64 = 1.0;
/// Log text kept if the page does not collect it
const LOG_KEPT: usize = 1 << 18;

#[derive(Default)]
struct Web {
    rom: Vec<u8>,
    flash: Vec<u8>,
    identity: Vec<u8>,
    files: Vec<(String, Vec<u8>)>,
    card: Option<Vec<u8>>,
    scene: Scene,
    /// An app of ours, an ELF file, that runs in the place of the stock firmware
    app: Option<Vec<u8>>,
    /// The app runs now. When it restarts the chip, the stock firmware does, as on the camera.
    in_app: bool,
    /// Why the app's last picture was not shown, or not as it is in the memory, as the log has it
    trouble: [Option<&'static str>; 2],
    /// From the first power-on; it stays while the camera is off, for its flash, card and clock
    machine: Option<Machine>,
    /// Seconds since power-on, at the camera's speed
    seconds: f64,
    power_button: bool,
    /// The power button is held down until then, whatever the page says
    pressed_until: f64,
    /// Bits of the power inputs besides the button
    cable: u32,
    /// Local date and time at the first power-on, in seconds since 1970
    clock: Option<f64>,
    /// Results for the page to read
    log: String,
    picture: Vec<u8>,
    sound: Vec<i16>,
}

thread_local!(static WEB: RefCell<Web> = RefCell::default());

fn with<T>(f: impl FnOnce(&mut Web) -> T) -> T {
    WEB.with_borrow_mut(f)
}

impl Web {
    /// `button`: switched on by the power button; if not, by an alarm or by the cable.
    fn power_on(&mut self, button: bool) -> Result<(), String> {
        match &mut self.machine {
            Some(m) => m.restart(),
            None => self.machine = Some(self.first_start()?),
        }
        self.seconds = 0.0;
        self.pressed_until = if button { POWER_ON_PRESS } else { 0.0 };
        self.in_app = self.app.is_some();
        self.trouble = [None; 2];
        if let Some(m) = &mut self.machine {
            m.undefined_handled = self.in_app;
        }
        if let (Some(elf), Some(m)) = (&self.app, &mut self.machine) {
            m.start_app(elf)?;
            // The press that switches the camera on is not for the app
            self.pressed_until = 0.0;
            self.power_button = false;
        }
        Ok(())
    }

    fn first_start(&mut self) -> Result<Machine, String> {
        if self.rom.len() != h92emu::image::ROM_SIZE
            || self.flash.len() != h92emu::image::FLASH_SIZE
        {
            return Err("the BootROM or the flash dump is missing, or has another size".into());
        }
        let mut m = Machine::from_reset(
            std::mem::take(&mut self.rom),
            std::mem::take(&mut self.flash),
        );
        if !self.identity.is_empty() {
            m.bus.per.flash.set_identity(&self.identity)?;
        }
        // A date the camera cannot hold is no reason not to start
        if let Some(t) = self.clock {
            match rtc::counter_seconds(t as i64) {
                Ok(s) => m.bus.per.pmu.set_seconds(s),
                Err(e) => self.log += &format!("[{e}]\n"),
            }
        }
        m.bus.per.sdc.card = self.card.take().map(Card::new);
        m.bus.scene = self.scene.clone();
        Ok(m)
    }

    fn set_card(&mut self, card: Option<Vec<u8>>) {
        match &mut self.machine {
            Some(m) => m.bus.per.sdc.card = card.map(Card::new),
            None => self.card = card,
        }
    }

    /// Runs for `time` seconds of the camera.
    fn run(&mut self, time: f64) -> Option<Stop> {
        let end = self.seconds + time;
        let m = self.machine.as_mut()?;
        while self.seconds < end {
            let button = self.power_button || self.seconds < self.pressed_until;
            m.bus.per.sys.power = button as u32 | self.cable;
            let hz = m.bus.per.sys.cpu_hz() as f64;
            let before = m.cpu.steps;
            let log = &mut self.log;
            let stop = if self.in_app {
                let stop = m.run(100_000, &[], |_| ());
                log.push_str(&String::from_utf8_lossy(&std::mem::take(
                    &mut m.bus.per.uart.out,
                )));
                let trouble = [m.bus.refused, m.bus.spoilt];
                if trouble != self.trouble {
                    self.trouble = trouble;
                    for why in trouble.into_iter().flatten() {
                        log.push_str(&format!("[picture not shown as it is: {why}]\n"));
                    }
                }
                stop
            } else {
                m.run(100_000, &[], |m| {
                    if let Some(t) = debug::debug_print(m) {
                        log.push_str(&t);
                    }
                })
            };
            self.seconds += ((m.cpu.steps - before) * CYCLES_PER_INSTRUCTION) as f64 / hz;
            match stop {
                Stop::Limit => {}
                Stop::Reset => {
                    m.restart();
                    if std::mem::take(&mut self.in_app) {
                        m.undefined_handled = false;
                        log.push_str(
                            "[the app has restarted the chip: the stock firmware starts]\n",
                        );
                    }
                }
                _ => return Some(stop),
            }
        }
        if self.log.len() > LOG_KEPT {
            self.log = "[log not collected in time: dropped]\n".into();
        }
        None
    }
}

/// A buffer for the page to fill; the call that uses it frees it.
#[no_mangle]
pub extern "C" fn h92_alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// # Safety
/// `p` and `len` must be those of an `h92_alloc` not yet used.
unsafe fn take(p: *mut u8, len: usize) -> Vec<u8> {
    unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, len)) }.into_vec()
}

/// Gives a dump: 0 BootROM, 1 flash, 2 flash identity (see `Flash::set_identity`); or 3, a card image, put in as
/// by `h92_card_new`.
/// # Safety
/// See `take`.
#[no_mangle]
pub unsafe extern "C" fn h92_load(kind: u32, p: *mut u8, len: usize) {
    let d = unsafe { take(p, len) };
    with(|w| match kind {
        0 => w.rom = d,
        1 => w.flash = d,
        2 => w.identity = d,
        _ => w.set_card(Some(d)),
    })
}

/// Adds a file for the next `h92_card_new`.
/// # Safety
/// See `take`.
#[no_mangle]
pub unsafe extern "C" fn h92_card_file(name: *mut u8, name_len: usize, p: *mut u8, len: usize) {
    let (name, d) = unsafe { (take(name, name_len), take(p, len)) };
    let name = String::from_utf8_lossy(&name).into_owned();
    with(|w| w.files.push((name, d)))
}

/// Puts in a freshly formatted card with the files given: a camera that is on must be switched on again. 0 when done;
/// the log says why not.
#[no_mangle]
pub extern "C" fn h92_card_new() -> u32 {
    with(|w| {
        let files = std::mem::take(&mut w.files);
        let r = cardimage::with_files(&cardimage::placed(files)).map(|c| w.set_card(Some(c)));
        report(w, r)
    })
}

/// Takes the card out, as `h92_card_new` puts one in.
#[no_mangle]
pub extern "C" fn h92_card_none() {
    with(|w| w.set_card(None))
}

/// Gives an app, an ELF file, to run in the place of the stock firmware from the next power-on; an empty one gives the
/// stock firmware back. 0 when done; the log says why not, and then nothing changes.
/// # Safety
/// See `take`.
#[no_mangle]
pub unsafe extern "C" fn h92_app(p: *mut u8, len: usize) -> u32 {
    let d = unsafe { take(p, len) };
    with(|w| {
        let r = if d.is_empty() {
            w.app = None;
            Ok(())
        } else {
            App::new(&d).map(|_| ()).map(|()| w.app = Some(d))
        };
        report(w, r)
    })
}

/// What the image sensor sees from now on: a picture of 4 bytes per pixel (R, G, B, not used), or with a width of 0
/// the test picture. 0 when done; the log says why not.
/// # Safety
/// See `take`.
#[no_mangle]
pub unsafe extern "C" fn h92_scene(p: *mut u8, len: usize, width: usize, height: usize) -> u32 {
    let d = unsafe { take(p, len) };
    with(|w| {
        let rgb = d
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| &p[..3])
            .copied()
            .collect();
        let r = match width {
            0 => Ok(Scene::Test),
            _ => Picture::new(width, height, rgb).map(Scene::Still),
        };
        let r = r.map(|s| {
            if let Some(m) = &mut w.machine {
                m.bus.scene = s.clone();
            }
            w.scene = s;
        });
        report(w, r)
    })
}

fn report(w: &mut Web, r: Result<(), String>) -> u32 {
    if let Err(e) = &r {
        w.log += &format!("[{e}]\n");
    }
    r.is_err() as u32
}

/// Sets the date and time for the first power-on: local time, in seconds since 1970. From then on the camera keeps it.
#[no_mangle]
pub extern "C" fn h92_clock(local: f64) {
    with(|w| w.clock = Some(local))
}

/// `button` 1: as by the power button, held for a second; 0: as by the cable. 0 when done; the log says why not.
#[no_mangle]
pub extern "C" fn h92_power_on(button: u32) -> u32 {
    with(|w| {
        let r = w.power_on(button != 0);
        report(w, r)
    })
}

/// Lets `time` seconds pass for a camera that is off. 1 when an alarm has switched it on.
#[no_mangle]
pub extern "C" fn h92_sleep(time: f64) -> u32 {
    with(|w| {
        let alarm = |m: &mut Machine| m.bus.per.pmu.sleep(time);
        (w.machine.as_mut().is_some_and(alarm) && w.power_on(false).is_ok()) as u32
    })
}

/// Runs for `time` seconds of the camera. 0 when it can go on, 2 when it has switched itself off, 1 when it has
/// stopped; the log says why.
#[no_mangle]
pub extern "C" fn h92_run(time: f64) -> u32 {
    with(|w| match w.run(time) {
        None => 0,
        Some(Stop::Off) => 2,
        Some(s) => report(w, Err(format!("stopped: {s:x?}"))),
    })
}

/// What is in the USB socket: 0 nothing, 1 a charger, 2 a computer.
#[no_mangle]
pub extern "C" fn h92_cable(kind: u32) {
    with(|w| {
        w.cable = if kind == 0 { 0 } else { CABLE };
        if let Some(m) = &mut w.machine {
            m.bus.per.usb.computer = kind == 2;
            m.bus.per.sys.power = m.bus.per.sys.power & !CABLE | w.cable;
        }
    })
}

#[no_mangle]
pub extern "C" fn h92_seconds() -> f64 {
    with(|w| w.seconds)
}

/// Holds a button, by the stock firmware's code, or lets go of it.
#[no_mangle]
pub extern "C" fn h92_button(code: u32, down: u32) {
    with(|w| {
        if code == POWER_BUTTON {
            w.power_button = down != 0;
            return;
        }
        let i = BUTTONS.iter().position(|b| *b == code);
        if let Some(m) = &mut w.machine {
            let held = &mut m.bus.per.adc.button;
            if down != 0 {
                *held = i;
            } else if *held == i {
                *held = None;
            }
        }
    })
}

/// Samples a second of the sound that `h92_get` gives
#[no_mangle]
pub extern "C" fn h92_sound_rate() -> u32 {
    with(|w| {
        let m = w.machine.as_ref();
        m.and_then(|m| m.bus.per.sound_rate()).unwrap_or(0) as u32
    })
}

/// How many times the picture on the display may have changed since power-on
#[no_mangle]
pub extern "C" fn h92_pictures() -> u32 {
    with(|w| {
        w.machine
            .as_ref()
            .map_or(0, |m| m.bus.screen.changes as u32)
    })
}

/// What is lit: bit 0 the screen, bit 1 the projector, which shows the same picture; bits 2 and 3 the blue and the red
/// LED. The red one counts while the camera is off, too.
#[no_mangle]
pub extern "C" fn h92_lights() -> u32 {
    with(|w| {
        w.machine.as_ref().map_or(0, |m| {
            let per = &m.bus.per;
            let lit = |pin| per.drives(pin) as u32;
            lit(pins::BACKLIGHT)
                | lit(pins::PROJECTOR) << 1
                | (per.blue_led() as u32) << 2
                | (per.red_led() as u32) << 3
        })
    })
}

/// Prepares one result and gives its address; `h92_len` gives its length in bytes. It is good until the next call.
/// 0 picture (R, G, B, A), 1 log since the last time, 2 sound since the last time (16 bits), 3 card image.
#[no_mangle]
pub extern "C" fn h92_get(what: u32) -> *const u8 {
    with(|w| match (what, &mut w.machine) {
        (0, Some(m)) => {
            w.picture = m.bus.screen.rgba();
            w.picture.as_ptr()
        }
        (1, _) => {
            w.picture = std::mem::take(&mut w.log).into_bytes();
            w.picture.as_ptr()
        }
        (2, Some(m)) => {
            let volume = m.bus.per.volume();
            let samples = m.bus.per.dac.samples.drain(..);
            w.sound = samples.map(|s| (s as f32 * volume) as i16).collect();
            w.sound.as_ptr().cast()
        }
        (3, Some(m)) => match &m.bus.per.sdc.card {
            Some(c) => c.data.as_ptr(),
            None => std::ptr::null(),
        },
        (3, None) => w.card.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
        _ => std::ptr::null(),
    })
}

/// The length of the last result of that kind
#[no_mangle]
pub extern "C" fn h92_len(what: u32) -> usize {
    with(|w| match (what, &w.machine) {
        (0 | 1, _) => w.picture.len(),
        (2, _) => w.sound.len() * 2,
        (_, Some(m)) => m.bus.per.sdc.card.as_ref().map_or(0, |c| c.data.len()),
        (_, None) => w.card.as_ref().map_or(0, Vec::len),
    })
}
