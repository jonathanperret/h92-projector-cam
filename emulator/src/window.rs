//! The window of the command line: picture, sound and buttons at the camera's speed, or as fast as this computer can if
//! that is slower. The emulator runs in a thread of its own, since the system stops the window's while it is moved.
use crate::{print_stale, POWER_BUTTON};
use h92emu::bus::{Screen, SCREEN_HEIGHT, SCREEN_WIDTH};
use h92emu::debug;
use h92emu::machine::{Machine, Stop};
use h92emu::periph::{adc::BUTTONS, pins, CYCLES_PER_INSTRUCTION};
use minifb::{Key, ScaleMode, Window, WindowOptions};
use sound::Sound;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

mod sound;
pub use system::display;

/// The keys of the web page (web/app.js), with the stock firmware's codes. minifb gives a key by its place on a US
/// keyboard on macOS and Windows, and by what is printed on it on X11: F, C and P are the same on a French one.
const KEYS: [(Key, u32); 8] = [
    (Key::F, 2),
    (Key::Key2, 2),
    (Key::Left, 7),
    (Key::P, POWER_BUTTON),
    (Key::C, 12),
    (Key::Right, 8),
    (Key::Enter, 1),
    (Key::NumPadEnter, 1),
];
const HELP: &str = "\
Keys, as they are on the camera:  F Projector      C Shutter
                                  \u{2190} Left           \u{2192} Right
                                  P Power          Enter OK
Closing the window ends the program.";

/// Instructions between two looks at the buttons and the clock
const SLICE: u64 = 100_000;
/// How long the power button stays down when the stock firmware is switched on, in seconds of the camera
const POWER_ON_PRESS: f64 = 1.0;
/// How far the camera's clock may be behind this computer's, in seconds, before the time lost is given up
const BEHIND: f64 = 0.2;
/// When the window is closed the camera goes on until it has written nothing to the card for `QUIET` seconds of its
/// time, but not longer than `LAST`: the stock firmware makes a folder in several writes, and between them the card is
/// not sound.
const QUIET: f64 = 0.2;
const LAST: f64 = 2.0;
/// Below this part of the camera's speed the title shows it
const SLOW: f64 = 0.97;

/// The strip below the picture that holds the power light, in pixels of the camera
const STRIP: usize = 8;
const HEIGHT: usize = SCREEN_HEIGHT + STRIP;
const BACKGROUND: u32 = 0x20_2020;

/// What the two threads tell each other
struct Shared {
    /// The buttons held, by their codes, the first pressed first
    held: Vec<u32>,
    closed: bool,
    picture: Vec<u32>,
    /// `picture` or `light` has changed
    fresh: bool,
    light: u32,
    projector: bool,
    /// Part of the camera's speed
    speed: f64,
    /// Seconds that the camera has run
    seconds: f64,
    /// The emulator has stopped
    over: bool,
}

/// What runs, and how it starts
pub struct Start<'a> {
    pub name: &'a str,
    /// An app was started, not the stock firmware
    pub app: bool,
    /// The power inputs but for the button
    pub power: u32,
    pub debug_print: bool,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs the machine in a window until it stops, or the window is closed: then the result is `None`.
pub fn play(m: &mut Machine, start: &Start) -> Result<Option<Stop>, String> {
    let options = WindowOptions {
        resize: true,
        scale_mode: ScaleMode::AspectRatioStretch,
        ..WindowOptions::default()
    };
    let mut title = format!("{} - H92 emulator", start.name);
    let mut window =
        Window::new(&title, 2 * SCREEN_WIDTH, 2 * HEIGHT, options).map_err(|e| e.to_string())?;
    window.set_target_fps(60);
    let (sound, _stream) = match sound::open() {
        Ok((sound, stream)) => (Some(sound), Some(stream)),
        Err(e) => {
            eprintln!("no sound: {e}");
            (None, None)
        }
    };
    eprintln!("{HELP}");
    let begun = Instant::now();

    let shared = Mutex::new(Shared {
        held: vec![],
        closed: false,
        picture: vec![0; SCREEN_WIDTH * SCREEN_HEIGHT],
        fresh: true,
        light: 0,
        projector: false,
        speed: 1.0,
        seconds: 0.0,
        over: false,
    });
    std::thread::scope(|s| {
        let emulator = s.spawn(|| {
            let _over = Over(&shared);
            system::hurry();
            run(m, start, &shared, sound.as_ref())
        });
        let (mut frame, mut size) = (vec![], (0, 0));
        while window.is_open() {
            let mut now = lock(&shared);
            if now.over {
                break;
            }
            let shown = title_of(start.name, &now);
            let new_size = window.get_size();
            if std::mem::take(&mut now.fresh) || size != new_size {
                size = (new_size.0.max(SCREEN_WIDTH), new_size.1.max(HEIGHT));
                draw(&mut frame, size, &now.picture, now.light);
                size = new_size;
            }
            drop(now);
            if title != shown {
                window.set_title(&shown);
                title = shown;
            }
            let (w, h) = (size.0.max(SCREEN_WIDTH), size.1.max(HEIGHT));
            if let Err(e) = window.update_with_buffer(&frame, w, h) {
                eprintln!("the window: {e}");
                break;
            }
            // The key-up of a window left with a key down goes to another one
            let active = system::active(&window);
            let down = |k| active && window.is_key_down(k);
            hold(down, &mut lock(&shared).held);
        }
        lock(&shared).closed = true;
        let stop = emulator.join().map_err(|_| "the emulator failed")?;
        eprintln!(
            "\n--- stopped: {}\n{:.1} s of the camera in {:.1} s",
            stop.as_ref()
                .map_or("the window was closed".into(), crate::describe),
            lock(&shared).seconds,
            begun.elapsed().as_secs_f64()
        );
        Ok(stop)
    })
}

/// Tells the window that the emulator's thread is over, also when it panics.
struct Over<'a>(&'a Mutex<Shared>);

impl Drop for Over<'_> {
    fn drop(&mut self) {
        lock(self.0).over = true;
    }
}

fn title_of(name: &str, now: &Shared) -> String {
    let mut title = format!("{name} - H92 emulator");
    if now.projector {
        title += " - projector on";
    }
    if now.speed < SLOW {
        title += &format!(" - {:.0} % of the camera's speed", now.speed * 100.0);
    }
    title
}

/// Brings the list of the buttons held up to date.
fn hold(down: impl Fn(Key) -> bool, held: &mut Vec<u32>) {
    for (_, code) in KEYS {
        let mut keys = KEYS.iter().filter(|(_, c)| *c == code);
        if !keys.any(|(k, _)| down(*k)) {
            held.retain(|c| *c != code);
        } else if !held.contains(&code) {
            held.push(code);
        }
    }
}

/// The picture enlarged by a whole factor, in the middle, and the power light below its left corner.
fn draw(frame: &mut Vec<u32>, (w, h): (usize, usize), picture: &[u32], light: u32) {
    frame.clear();
    frame.resize(w * h, BACKGROUND);
    let k = (w / SCREEN_WIDTH).min(h / HEIGHT);
    let (left, top) = ((w - k * SCREEN_WIDTH) / 2, (h - k * HEIGHT) / 2);
    for y in 0..k * SCREEN_HEIGHT {
        let from = &picture[y / k * SCREEN_WIDTH..][..SCREEN_WIDTH];
        let to = &mut frame[(top + y) * w + left..][..k * SCREEN_WIDTH];
        for (to, p) in to.chunks_mut(k).zip(from) {
            to.fill(*p);
        }
    }
    let (size, y) = (STRIP / 2 * k, top + (SCREEN_HEIGHT + STRIP / 4) * k);
    for y in y..y + size {
        frame[y * w + left + size..][..size].fill(light);
    }
}

fn pixels(screen: &Screen) -> Vec<u32> {
    let rgba = screen.rgba();
    rgba.as_chunks()
        .0
        .iter()
        .map(|[r, g, b, _]| u32::from_be_bytes([0, *r, *g, *b]))
        .collect()
}

/// The emulator's thread
fn run(
    m: &mut Machine,
    start: &Start,
    shared: &Mutex<Shared>,
    sound: Option<&Sound>,
) -> Option<Stop> {
    let mut in_app = start.app;
    // An app handles the exception itself, as on the camera
    m.undefined_handled = in_app;
    // Seconds of the camera, and the moment here that belongs to `begun` of them
    let mut seconds = 0.0;
    let (mut clock, mut begun) = (Instant::now(), 0.0);
    let (mut measured, mut measured_at) = (Instant::now(), 0.0);
    let mut seen = None;
    let mut trouble = [None; 2];
    // When the card was last written, and when the window was closed
    let (mut written, mut written_at, mut closed) = (0, -QUIET, None);
    loop {
        let now = lock(shared);
        if now.closed {
            let since = *closed.get_or_insert(seconds);
            if seconds - written_at > QUIET || seconds - since > LAST {
                return None;
            }
        }
        let mut held = now.held.clone();
        drop(now);
        if !start.app && seconds < POWER_ON_PRESS {
            held.push(POWER_BUTTON);
        }
        m.bus.per.sys.power = start.power | held.contains(&POWER_BUTTON) as u32;
        let mut buttons = held
            .iter()
            .filter_map(|c| BUTTONS.iter().position(|b| b == c));
        (m.bus.per.adc.button, m.bus.per.adc.second) = (buttons.next(), buttons.next());

        let (before, hz) = (m.cpu.steps, m.bus.per.sys.cpu_hz() as f64);
        let stop = if start.debug_print && !in_app {
            m.run(SLICE, &[], |m| {
                if let Some(t) = debug::debug_print(m) {
                    eprintln!("{}", t.trim_end());
                }
            })
        } else {
            m.run(SLICE, &[], |_| ())
        };
        seconds += ((m.cpu.steps - before) * CYCLES_PER_INSTRUCTION) as f64 / hz;
        lock(shared).seconds = seconds;
        if m.bus.per.sdc.bytes_written != written {
            (written, written_at) = (m.bus.per.sdc.bytes_written, seconds);
        }
        m.bus.per.uart.out.clear(); // it has been printed

        if let (Some(sound), Some(rate)) = (sound, m.bus.per.sound_rate()) {
            let volume = m.bus.per.volume() / 32768.0;
            let samples = m.bus.per.dac.samples.drain(..);
            sound.give(samples.map(|s| s as f32 * volume), rate as f64);
        }
        let lit = |pin| m.bus.per.drives(pin);
        let light = match (m.bus.per.blue_led(), m.bus.per.red_led()) {
            (true, true) => 0xa0_40ff,
            (true, false) => 0x30_60ff,
            (false, true) => 0xff_3020,
            (false, false) => 0,
        };
        let look = (m.bus.screen.changes, lit(pins::BACKLIGHT), light);
        if seen != Some(look) {
            seen = Some(look);
            let picture = if look.1 {
                pixels(&m.bus.screen)
            } else {
                vec![0; SCREEN_WIDTH * SCREEN_HEIGHT]
            };
            let mut now = lock(shared);
            (now.picture, now.light, now.fresh) = (picture, light, true);
        }
        let new = [m.bus.refused, m.bus.spoilt];
        if in_app && trouble != new {
            trouble = new;
            for why in new.into_iter().flatten() {
                eprintln!("picture not shown as it is: {why}");
            }
        }

        match stop {
            Stop::Limit => {}
            Stop::Reset => {
                print_stale(m);
                m.restart();
                if std::mem::take(&mut in_app) {
                    m.undefined_handled = false;
                    eprintln!("the app has restarted the chip: the stock firmware starts");
                }
            }
            _ => return Some(stop),
        }

        let passed = measured.elapsed().as_secs_f64();
        if passed > 0.5 {
            let speed = (seconds - measured_at) / passed;
            (measured, measured_at) = (Instant::now(), seconds);
            if let Some(sound) = sound {
                sound.set_speed(if speed < SLOW { speed } else { 1.0 });
            }
            let mut now = lock(shared);
            (now.speed, now.projector) = (speed, m.bus.per.drives(pins::PROJECTOR));
        }
        let ahead = seconds - begun - clock.elapsed().as_secs_f64();
        if closed.is_some() {
            continue;
        }
        if ahead > 0.0 {
            std::thread::sleep(Duration::from_secs_f64(ahead));
        } else if ahead < -BEHIND {
            (clock, begun) = (Instant::now(), seconds);
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::ffi::{c_char, c_void, CStr};

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, priority: i32) -> i32;
        fn CGSessionCopyCurrentDictionary() -> *const c_void;
    }
    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
    }

    /// The program runs in a session with a screen.
    pub fn display() -> bool {
        // SAFETY: takes nothing; the dictionary that it gives is kept, once in the program's life
        unsafe { !CGSessionCopyCurrentDictionary().is_null() }
    }

    /// Someone waits for what this thread does: it goes before builds and the like when the computer is busy.
    pub fn hurry() {
        const USER_INTERACTIVE: u32 = 0x21;
        // SAFETY: changes only the thread that calls it; if refused, the thread stays as it was
        unsafe { pthread_set_qos_class_self_np(USER_INTERACTIVE, 0) };
    }

    /// The program is the one that gets the keys. minifb's own `is_active` does not follow that on macOS.
    pub fn active(_: &minifb::Window) -> bool {
        let class: &CStr = c"NSApplication";
        // SAFETY: the types are those of +[NSApplication sharedApplication] and -[NSApplication isActive], and this is
        // the main thread, where the window is
        unsafe {
            let send = objc_msgSend as unsafe extern "C" fn();
            let shared: extern "C" fn(*mut c_void, *const c_void) -> *mut c_void =
                std::mem::transmute(send);
            let is: extern "C" fn(*mut c_void, *const c_void) -> bool = std::mem::transmute(send);
            let app = shared(
                objc_getClass(class.as_ptr()),
                sel_registerName(c"sharedApplication".as_ptr()),
            );
            is(app, sel_registerName(c"isActive".as_ptr()))
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    /// There is a screen to open a window on: on Linux an X server, also that of a Wayland desktop.
    pub fn display() -> bool {
        cfg!(windows) || std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty())
    }
    pub fn hurry() {}
    pub fn active(window: &minifb::Window) -> bool {
        window.is_active()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enlarged() {
        let picture: Vec<u32> = (1..=(SCREEN_WIDTH * SCREEN_HEIGHT) as u32).collect();
        let mut frame = vec![];
        for (w, h, k) in [
            (320, HEIGHT, 1),
            (640, 2 * HEIGHT, 2),
            (1000, 900, 3),
            (2000, 500, 2),
        ] {
            draw(&mut frame, (w, h), &picture, 0xabcdef);
            assert_eq!(frame.len(), w * h);
            let (left, top) = ((w - 320 * k) / 2, (h - HEIGHT * k) / 2);
            for y in 0..240 * k {
                for x in 0..320 * k {
                    let p = picture[y / k * 320 + x / k];
                    assert_eq!(frame[(top + y) * w + left + x], p, "{x} {y} of {w} x {h}");
                }
            }
            let rest = |p: &&u32| **p == BACKGROUND || **p == 0xabcdef;
            let outside = frame.iter().filter(rest).count();
            assert!(outside >= w * h - 320 * 240 * k * k);
            let light = frame.iter().filter(|p| **p == 0xabcdef).count();
            assert_eq!(light, 16 * k * k);
        }
    }

    #[test]
    fn keys() {
        let mut held = vec![];
        hold(|k| k == Key::Left, &mut held);
        hold(|k| [Key::Left, Key::F].contains(&k), &mut held);
        assert_eq!(held, [7, 2]);
        hold(|k| [Key::NumPadEnter, Key::F].contains(&k), &mut held);
        assert_eq!(held, [2, 1]);
        hold(|_| false, &mut held);
        assert!(held.is_empty());
    }
}
