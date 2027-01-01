//! What a program on the computer can do with any app while the camera's USB link is there: read the screen, press buttons, show
//! pictures of its own, set the clock. `tools/remote.py` is that program.
//!
//! The app needs to do nothing for it, and notices nothing: [`crate::screen::Screen`] and [`crate::buttons::Buttons`] do their
//! part. What takes long, or needs a driver of the app's, waits until the app looks at its buttons: it is then at work with
//! none.
//!
//! | `bRequest` | Way | `wValue` | Data |
//! |---|---|---|---|
//! | [`STATUS`] | in | 0 | 28 bytes, see [`State::status`] |
//! | [`PICTURE`] | in | Place of a pixel, halved | Pixels from there on, packed ([`runs`]), in the order of [`Frame`] |
//! | [`TAKE`] | out | 1, or 0 to forget it | None. Keeps the app's last picture for [`PICTURE`] |
//! | [`BUTTONS`] | out | 0 | A bit for each button, 0, milliseconds (2 bytes) |
//! | [`FILE`] | out | 0 | Length, 4 bytes, of a JPEG file that follows |
//! | [`DATA`] | out | Place in the file | A part of it |
//! | [`SHOW`] | out | 1, or 0 for the app's screen | None. The file must be whole |
//! | [`LAMP`] | out | 1 on, 0 off | None |
//! | [`TIME`] | in | 0 | The clock, as of the last [`ASK_TIME`]: seconds since 1970, 4 bytes |
//! | [`ASK_TIME`] | out | 0 | None |
//! | [`SET_TIME`] | out | 0 | Milliseconds since 1970, 8 bytes, in the camera's time zone |
//!
//! Numbers have their low byte first. What is not in this table, too long, or out of range is refused. **After [`QUIET`]
//! without one of these requests, or when the cable goes, all is as if there had been no computer**: no button is held, the
//! app's screen is back, and the lamp is off if the computer had switched it on.
mod fingers;
mod runs;

use crate::buttons::{Button, Event};
use crate::clock::{Clock, ClockError, DateTime};
use crate::image::{self, jpeg_size, Images, Pixels};
use crate::lamp;
use crate::screen::{Frame, HEIGHT, PIXELS, WIDTH};
use crate::{Instant, Micros};
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use critical_section::Mutex;
use fingers::Fingers;
use gpcv2247f::{display, Peripherals};

const STATUS: u8 = 0x20;
const PICTURE: u8 = 0x21;
const TAKE: u8 = 0x22;
const BUTTONS: u8 = 0x23;
const FILE: u8 = 0x30;
const DATA: u8 = 0x31;
const SHOW: u8 = 0x32;
const LAMP: u8 = 0x33;
const ASK_TIME: u8 = 0x40;
const TIME: u8 = 0x41;
const SET_TIME: u8 = 0x42;

/// The longest answer
const ANSWER: usize = 4096;
/// Without a word from the computer for so long, it is gone
const QUIET: Micros = Micros::from_secs(3);
/// The longest time for a button, and the longest file: places in it have 16 bits
const LONGEST_PRESS: u16 = 10_000;
const LONGEST_FILE: usize = 0x1_0000;
/// In seconds since 1970: [`TIME`] has 4 bytes
const LAST_TIME: u64 = u32::MAX as u64;

/// The app's last picture that the computer has asked for
enum Taken {
    None,
    /// The address of the [`Frame`] that the screen shows; [`about_to_change`] copies it when the app wants the memory back
    Live(usize),
    Copy(Pixels),
}

enum Job {
    Show(Vec<u8>),
    SetTime(u64, Instant),
    AskTime,
}
/// Why a job failed, as the status has it; 0 is none
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Trouble {
    None = 0,
    /// Not a baseline JPEG file of 240 x 320 pixels
    BadPicture = 1,
    NoMemory = 2,
    TimedOut = 3,
    /// The flash has no settings of the stock firmware, which name the year
    NoYear = 4,
    OutOfRange = 5,
}

struct State {
    /// The last word from the computer; `None` once it has gone
    asked: Option<Instant>,
    /// The same, kept
    last: Option<Instant>,
    fingers: Fingers,
    /// The button that the app sees held; button events that it has had
    /// A bit for each, as in `fingers`
    app_buttons: u8,
    events: u16,
    battery: u16,
    taken: Taken,
    /// Pictures that the app has sent; those of them that were not the same as the one before; when the last such came
    pictures: u32,
    changes: u32,
    changed: Micros,
    file: Vec<u8>,
    /// The length that it is to have
    length: usize,
    job: Option<Job>,
    working: bool,
    /// The picture of the job is still to be shown
    wanted: bool,
    trouble: Trouble,
    time: u32,
    /// The computer's picture that covers the app's, and the one before it, for as long as the display reads it
    cover: Option<Pixels>,
    old: Option<Pixels>,
    lamp: bool,
}

static STATE: Mutex<RefCell<Option<Box<State>>>> = Mutex::new(RefCell::new(None));
type Work = Cell<Option<fn()>>;
/// [`work`], once there is a link: an app without one does not contain it.
static WORK: Mutex<Work> = Mutex::new(Cell::new(None));
/// The address of the app's last picture, a static [`Frame`]. Kept from the start: the link may come later.
static FRONT: Mutex<Cell<Option<usize>>> = Mutex::new(Cell::new(None));

/// Calls `f` with the state, unless there is none or it is at work: a message from a fault in the middle.
fn with<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    critical_section::with(|cs| Some(f(STATE.borrow(cs).try_borrow_mut().ok()?.as_mut()?)))
}

/// Before the first request: whoever puts the link on USB calls it. The second time it does nothing.
pub(crate) fn open() {
    if with(|_| ()).is_none() {
        let state = Box::new(State::new());
        critical_section::with(|cs| {
            *STATE.borrow(cs).borrow_mut() = Some(state);
            WORK.borrow(cs).set(Some(work));
        });
    }
}

/// Answers a request of the computer, with up to `most` bytes. `None` if it is refused. This and [`take`] never wait.
pub(crate) fn give(request: u8, value: u16, most: usize) -> Option<Vec<u8>> {
    let now = Instant::now();
    with(|s| {
        (s.asked, s.last) = (Some(now), Some(now));
        s.give(request, value, most.min(ANSWER), now)
    })?
}

/// Takes a request with what the computer sends; whether it was done, or will be.
pub(crate) fn take(request: u8, value: u16, data: &[u8]) -> bool {
    let now = Instant::now();
    with(|s| {
        (s.asked, s.last) = (Some(now), Some(now));
        s.take(request, value, data, now)
    }) == Some(true)
}

/// When the computer last asked for something of this module, if it ever has.
pub fn last_request() -> Option<Instant> {
    with(|s| s.last).flatten()
}

impl State {
    fn new() -> State {
        State {
            asked: None,
            last: None,
            fingers: Fingers::default(),
            app_buttons: 0,
            events: 0,
            battery: 0,
            taken: Taken::None,
            pictures: 0,
            changes: 0,
            changed: Micros(0),
            file: Vec::new(),
            length: 0,
            job: None,
            working: false,
            wanted: false,
            trouble: Trouble::None,
            time: 0,
            cover: None,
            old: None,
            lamp: false,
        }
    }

    fn give(&mut self, request: u8, value: u16, most: usize, now: Instant) -> Option<Vec<u8>> {
        match request {
            STATUS => {
                let status = self.status(now, board());
                Some(status[..most.min(status.len())].into())
            }
            PICTURE => {
                let pixels = match &self.taken {
                    Taken::None => return None,
                    // SAFETY: a static picture, whole; the app does not change it before `about_to_change`
                    Taken::Live(frame) => &unsafe { &*(*frame as *const Frame) }.0,
                    Taken::Copy(pixels) => pixels.as_slice(),
                };
                let rest = pixels.get(2 * value as usize..)?;
                let mut packed = Vec::with_capacity(most);
                (runs::pack(rest, &mut packed, most) > 0).then_some(packed)
            }
            TIME => Some(self.time.to_le_bytes()[..most.min(4)].into()),
            _ => None,
        }
    }

    /// Numbers of 4 bytes: pictures, changes, milliseconds since the last change, milliseconds since the start. Of 2: the
    /// battery as in [`crate::buttons::Buttons::battery_raw`], button events. Of 1: `board`, more flags (1 the computer's
    /// picture is shown, 2 a picture is kept, 4 a job waits or runs), its trouble, buttons held by the computer, the buttons
    /// that the app sees, 0, 0, 0.
    fn status(&self, now: Instant, board: u8) -> [u8; 28] {
        let now = Micros(now.as_micros());
        let mut b = [0; 28];
        for (to, n) in b.as_chunks_mut::<4>().0.iter_mut().zip([
            self.pictures,
            self.changes,
            (now - self.changed).as_millis() as u32,
            now.as_millis() as u32,
            self.battery as u32 | (self.events as u32) << 16,
        ]) {
            *to = n.to_le_bytes();
        }
        let busy = self.job.is_some() || self.working;
        b[20] = board;
        b[21] = self.cover.is_some() as u8 | (!matches!(self.taken, Taken::None) as u8) << 1 | (busy as u8) << 2;
        b[22] = self.trouble as u8;
        b[23] = self.fingers.held(now);
        b[24] = self.app_buttons;
        b
    }

    fn take(&mut self, request: u8, value: u16, data: &[u8], at: Instant) -> bool {
        let now = Micros(at.as_micros());
        let free = self.job.is_none() && !self.working;
        match (request, data) {
            (TAKE, []) if value <= 1 => {
                let front = critical_section::with(|cs| FRONT.borrow(cs).get());
                self.taken = match front {
                    Some(f) if value == 1 => Taken::Live(f),
                    None if value == 1 => return false,
                    _ => Taken::None,
                };
            }
            (BUTTONS, &[buttons, 0, low, high]) => {
                let time = u16::from_le_bytes([low, high]);
                return time <= LONGEST_PRESS && self.fingers.press(buttons, Micros::from_millis(time as u64), now);
            }
            (FILE, &[a, b, c, d]) => {
                let length = u32::from_le_bytes([a, b, c, d]) as usize;
                self.length = 0;
                self.file = Vec::new();
                if !(1..=LONGEST_FILE).contains(&length) || self.file.try_reserve_exact(length).is_err() {
                    return false;
                }
                self.length = length;
            }
            (DATA, data) => {
                let place = value as usize;
                if data.is_empty() || place > self.file.len() || place + data.len() > self.length {
                    return false;
                }
                // The same part again, if its answer was lost
                self.file.truncate(place);
                self.file.extend(data);
            }
            (SHOW, []) if value == 1 => {
                if !free || self.length == 0 || self.file.len() < self.length {
                    return false;
                }
                self.length = 0;
                self.wanted = true;
                self.job = Some(Job::Show(core::mem::take(&mut self.file)));
            }
            (SHOW, []) if value == 0 => self.uncover(),
            (LAMP, []) if value <= 1 => {
                self.lamp = value == 1;
                lamp::set(self.lamp);
            }
            (SET_TIME, data) if free => {
                let Ok(time) = data.try_into().map(u64::from_le_bytes) else {
                    return false;
                };
                if time >= LAST_TIME * 1000 {
                    return false;
                }
                self.job = Some(Job::SetTime(time, at));
            }
            (ASK_TIME, []) if free => self.job = Some(Job::AskTime),
            _ => return false,
        }
        true
    }

    fn gone(&mut self) {
        self.asked = None;
        self.fingers = Fingers::default();
        self.taken = Taken::None;
        (self.file, self.length) = (Vec::new(), 0);
        self.uncover();
        if core::mem::take(&mut self.lamp) {
            lamp::set(false);
        }
    }
    /// The app's screen comes back, and a picture that waits is not shown.
    fn uncover(&mut self) {
        self.wanted = false;
        if matches!(self.job, Some(Job::Show(_))) {
            self.job = None;
        }
        if self.cover.is_some() {
            // SAFETY: no picture
            unsafe { display::cover(None) };
            self.replace_cover(None);
        }
    }
    /// Once the display has the new one, or none: keeps the one before for as long as it is still read.
    fn replace_cover(&mut self, new: Option<Pixels>) {
        for picture in [self.old.take(), core::mem::replace(&mut self.cover, new)]
            .into_iter()
            .flatten()
        {
            // One at most is
            if display::is_sending(picture.as_slice().as_ptr()) {
                self.old = Some(picture);
            }
        }
    }
}

/// Every 10 ms, in the interrupt: has the computer gone?
#[cfg_attr(not(target_os = "none"), allow(dead_code))] // called by the runtime
pub(crate) fn tick() {
    with(|s| {
        // The app, or the owner's button, has switched it off since
        s.lamp &= board() & LAMP_ON != 0;
        if s.asked
            .is_some_and(|at| at.elapsed() > QUIET || !crate::external_power())
        {
            s.gone();
        }
    });
}

/// The app looks at its buttons, so it has no other driver at work: the time for what needs one.
pub(crate) fn turn() {
    if let Some(work) = critical_section::with(|cs| WORK.borrow(cs).get()) {
        work()
    }
}
fn work() {
    let job = with(|s| {
        if s.old
            .as_ref()
            .is_some_and(|p| !display::is_sending(p.as_slice().as_ptr()))
        {
            s.old = None;
        }
        s.working = s.job.is_some();
        s.job.take()
    });
    let Some(job) = job.flatten() else { return };
    // SAFETY: the app has these drivers, and is not in the middle of a call of theirs; each call sets its block up anew
    let p = unsafe { Peripherals::steal() };
    let mut clock = Clock::new(p.rtc, p.ext_rtc);
    let trouble = match job {
        Job::Show(file) => show(file, Images::new(p.codec1, p.scaler0)),
        Job::SetTime(time, at) => {
            let now = DateTime::from_seconds((time + at.elapsed().as_millis() + 500) / 1000);
            clock.set(now).map_err(Trouble::from)
        }
        Job::AskTime => clock.now().map_err(Trouble::from).map(|t| {
            with(|s| s.time = t.seconds() as u32);
        }),
    };
    with(|s| {
        s.working = false;
        s.trouble = trouble.err().unwrap_or(Trouble::None);
    });
}

fn show(file: Vec<u8>, mut images: Images) -> Result<(), Trouble> {
    // Turned already, as the panel wants it: [`Frame`]
    if jpeg_size(&file)? != (HEIGHT, WIDTH) {
        return Err(Trouble::BadPicture);
    }
    let picture = images.decode_jpeg_to(&file, HEIGHT, WIDTH)?.into_pixels();
    with(|s| {
        // Unless the computer has gone meanwhile, or wants the app's screen back
        if s.wanted {
            // SAFETY: whole, and `replace_cover` keeps it until it is not read any more
            unsafe { display::cover(Some(picture.as_slice().as_ptr())) };
            s.replace_cover(Some(picture));
        }
    });
    Ok(())
}

impl From<image::Error> for Trouble {
    fn from(e: image::Error) -> Trouble {
        match e {
            image::Error::NoMemory => Trouble::NoMemory,
            image::Error::TimedOut => Trouble::TimedOut,
            _ => Trouble::BadPicture,
        }
    }
}
impl From<ClockError> for Trouble {
    fn from(e: ClockError) -> Trouble {
        match e {
            ClockError::TimedOut => Trouble::TimedOut,
            ClockError::NoYear => Trouble::NoYear,
            ClockError::OutOfRange => Trouble::OutOfRange,
        }
    }
}

/// The app has a new picture, `new`, which the screen shows from now on, and is about to draw over `old`, the one before.
/// Not in an interrupt.
pub(crate) fn about_to_change(new: &Frame, old: &Frame) {
    let address = |f: &Frame| core::ptr::from_ref(f) as usize;
    let old_address = address(old);
    critical_section::with(|cs| FRONT.borrow(cs).set(Some(address(new))));
    let wanted = || with(|s| matches!(s.taken, Taken::Live(f) if f == old_address)) == Some(true);
    if wanted() {
        match Pixels::new(PIXELS) {
            Ok(mut copy) => {
                copy.as_mut_slice().copy_from_slice(&old.0);
                with(|s| {
                    if matches!(s.taken, Taken::Live(f) if f == old_address) {
                        s.taken = Taken::Copy(copy);
                    }
                });
            }
            // An app that has taken all the memory waits instead, until the computer has read it
            Err(_) => {
                let start = Instant::now();
                while wanted() {
                    if start.elapsed() > Micros::from_secs(1) {
                        with(|s| s.taken = Taken::None);
                    }
                }
            }
        }
    }
    // Compared only for a computer: it takes a while
    if let Some(watched) = with(|s| s.asked.is_some()) {
        let changed = !watched || new.0 != old.0;
        let now = Micros(Instant::now().as_micros());
        with(|s| {
            s.pictures = s.pictures.wrapping_add(1);
            if changed {
                s.changes = s.changes.wrapping_add(1);
                s.changed = now;
            }
        });
    }
}

/// The buttons that the computer holds, a bit for each by its place in [`crate::buttons::Button`].
pub(crate) fn pressed(now: Instant) -> u8 {
    with(|s| s.fingers.held(Micros(now.as_micros()))).unwrap_or_default()
}
/// What the app gets from its buttons.
pub(crate) fn button_event(event: Event) {
    let now = Micros(Instant::now().as_micros());
    with(|s| {
        s.events = s.events.wrapping_add(1);
        match event {
            Event::Pressed(button) => {
                s.fingers.seen(button, now);
                s.app_buttons |= 1 << button as u8;
            }
            Event::Released(button, _) => s.app_buttons &= !(1 << button as u8),
        }
    });
}
/// A button has done its work without the app, which gets no event of it. For the computer both have come, down and up.
pub(crate) fn seen_without_app(button: Button) {
    let now = Micros(Instant::now().as_micros());
    with(|s| {
        s.events = s.events.wrapping_add(2);
        s.fingers.seen(button, now);
    });
}
pub(crate) fn battery(value: u16) {
    with(|s| s.battery = value);
}

/// Before another program, which does not know that the computer has switched the lamp on.
#[cfg(target_os = "none")]
pub(crate) fn lamp_off_if_ours() {
    if with(|s| s.lamp) == Some(true) {
        lamp::set(false);
    }
}

/// Before the loader, which begins with an empty heap: nothing is freed, since the heap of before is no more.
#[cfg(target_os = "none")]
pub(crate) fn forget() {
    core::mem::forget(critical_section::with(|cs| {
        WORK.borrow(cs).set(None);
        FRONT.borrow(cs).set(None);
        STATE.borrow(cs).take()
    }));
}

/// Of [`board`]: a cable, the lamp, the screen's light
const CABLE: u8 = 1;
const LAMP_ON: u8 = 2;
const LIGHT: u8 = 4;

fn board() -> u8 {
    let flag = |on, flag| if on { flag } else { 0 };
    flag(cable(), CABLE) | flag(lamp::is_on(), LAMP_ON) | flag(light(), LIGHT)
}
#[cfg(target_os = "none")]
pub(crate) fn light() -> bool {
    use gpcv2247f::regs::gpio::{PORT_STRIDE, R_IOA_O_DATA};
    R_IOA_O_DATA.step(2, PORT_STRIDE).any(1 << 5)
}
#[cfg(target_os = "none")]
use crate::external_power as cable;
/// On the computer, for the tests.
#[cfg(not(target_os = "none"))]
pub(crate) fn light() -> bool {
    true
}
#[cfg(not(target_os = "none"))]
fn cable() -> bool {
    true
}

#[cfg(test)]
mod tests;
