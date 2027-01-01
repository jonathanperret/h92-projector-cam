//! The image sensor: live pictures and photos.
//!
//! ```ignore
//! h.sensor.start(&mut h.i2c, Size::Middle)?;
//! while h.buttons.poll() != Some(Event::Pressed(Button::Ok)) {
//!     h.screen.show_rows(h.sensor.next_frame(&mut h.i2c)?)?;
//! }
//! let file = h.sensor.take_photo(90)?;
//! ```
//!
//! What talks to the sensor borrows `h.i2c` for the time of the call, so an app can use the bus for other devices in
//! between.
//!
//! The sensor, the MIPI input and the image processor are set as the stock firmware sets them, from a table
//! ([`stock`]): what most of those registers do is not known (`soc/camera-input.md`).
mod auto;
mod stock;

pub use auto::{Balance, Exposure, Mains};

use crate::image::{self, Pixels};
use crate::screen::{Rows, HEIGHT, WIDTH};
use crate::{sleep, Micros, TimedOut};
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::RefCell;
use critical_section::Mutex;
use embedded_hal::i2c::I2c as _;
use gpcv2247f::gpio::Output;
use gpcv2247f::i2c::{I2c, I2cError};
use gpcv2247f::interrupt::{self, Irq};
use gpcv2247f::jpeg::Codec;
use gpcv2247f::reg::Reg;
use gpcv2247f::regs::csi::R_CSI_TG_CTRL1;
use gpcv2247f::regs::system::{R_SYSTEM_CTRL, R_SYSTEM_MIPI_CTRL};
use gpcv2247f::scaler::{Format, Live};
use gpcv2247f::time::wait_until;
use gpcv2247f::{cache, mem, peripherals};

/// The sensor's address on the bus, 7 bits.
pub const ADDRESS: u8 = 0x40;

/// Whether it answers.
pub fn is_awake(i2c: &mut I2c) -> bool {
    i2c.write(ADDRESS, &[]).is_ok()
}

/// Gives it its clock and switches the image processor's input on, for 20 ms. It answers from then on, until the camera
/// is switched off. To read its registers only: [`Sensor::start`] does it by itself.
pub fn awaken(i2c: &mut I2c) -> Result<(), I2cError> {
    // The rest of the last one belongs to the USB, whose interrupt may change it meanwhile
    let wake = [
        (R_SYSTEM_CTRL, 0x2900, 0x2900),
        (R_CSI_TG_CTRL1, 0x4800, 0x4800),
        (R_SYSTEM_MIPI_CTRL, 0x1F, 0x19),
    ];
    let set = |r: Reg, mask: u32, v: u32| critical_section::with(|_| r.modify(|old| old & !mask | v));
    let old = wake.map(|(r, mask, v)| {
        let was = r.read() & mask;
        set(r, mask, v);
        (r, mask, was)
    });
    sleep(Micros::from_millis(20));
    let answer = i2c.write(ADDRESS, &[]);
    for (register, mask, value) in old {
        set(register, mask, value);
    }
    answer
}

/// A write of the stock firmware.
enum Step {
    Write(u32, u32),
    /// Address, bits to change, their new values
    Bits(u32, u32, u32),
    /// Words from an address on
    Table(u32, &'static [u32]),
}

fn play(steps: &[Step]) {
    // SAFETY: registers of the image processor, of MIPI and of the sensor's clock, which this module owns
    let reg = |a: u32| unsafe { Reg::at(a) };
    for s in steps {
        match *s {
            // Those of the system are shared with the other drivers
            Step::Bits(a, mask, v) => critical_section::with(|_| reg(a).modify(|old| old & !mask | v)),
            Step::Write(a, v) => reg(a).write(v),
            Step::Table(a, words) => {
                for (i, v) in words.iter().enumerate() {
                    reg(a).step(i, 4).write(*v);
                }
            }
        }
    }
}

const fn cdsp(offset: u32) -> Reg {
    // SAFETY: the image processor (`soc/camera-input.md`)
    unsafe { Reg::at(0xD080_0000 + offset) }
}
const RED_GAIN: Reg = cdsp(0xC0);
const BLUE_GAIN: Reg = cdsp(0xC8);
const FLAGS: Reg = cdsp(0x164);
const INPUT_CTRL: Reg = cdsp(0x228);
const MEASURED_A: Reg = cdsp(0x418);
const MEASURED_B: Reg = cdsp(0x41C);
const FLAGS2: Reg = cdsp(0x67C);
/// In `FLAGS`
const PICTURE: u32 = 1 << 4;
// SAFETY: the MIPI input, the same page
const MIPI_CTRL: Reg = unsafe { Reg::at(0xD0F0_0000) };

/// The whole of the sensor's picture, instead of [`stock::CROP`]: what those registers hold before an app of the stock
/// firmware is open.
const WHOLE: &[Step] = &[
    Step::Write(0xD080_00DC, 0),
    Step::Write(0xD080_00E4, 0),
    Step::Write(0xD080_00E0, 0x500),
    Step::Write(0xD080_00E8, 0x2D0),
    Step::Write(0xD080_00D8, 0),
    Step::Bits(0xD080_00B8, 0x990, 0),
    Step::Write(0xD080_0230, 0x8A0),
    Step::Write(0xD080_0178, 0x500),
    Step::Write(0xD080_0170, 0xA0),
    Step::Write(0xD080_0208, 0x500),
    Step::Bits(0xD080_028C, 0xFFF_0000, 0x500_0000),
    Step::Write(0xD080_0304, 0x2D0_0500),
    Step::Write(0xD080_030C, 0x2D0_0500),
    Step::Bits(0xD080_028C, 0x8000_0003, 0x8000_0003),
    Step::Bits(0xD080_0228, 0xB0, 0xA0),
];

/// Why the sensor gives no pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// It does not answer on its bus: not awake, or its cable is out
    NoSensor,
    /// It answers, and no picture arrives
    NoPictures,
    NoMemory,
}

/// The part of the sensor's 1280 x 720 pixels that is used, for the live pictures and for photos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// The middle, 960 x 720: it fills the screen. As the stock firmware's Video takes it
    Middle,
    /// All, 1280 x 720: the live pictures have black bars above and below. **Not used by the stock firmware**
    Whole,
}
impl Size {
    /// Width and height of a photo.
    pub const fn photo(self) -> (usize, usize) {
        match self {
            Size::Middle => (960, 720),
            Size::Whole => (1280, 720),
        }
    }
    /// Lines of a live picture, in the middle of the screen's.
    const fn lines(self) -> usize {
        match self {
            Size::Middle => HEIGHT,
            Size::Whole => WIDTH * 720 / 1280,
        }
    }
    /// The pixels before them.
    const fn above(self) -> usize {
        (HEIGHT - self.lines()) / 2 * WIDTH
    }
}

const PIXELS: usize = WIDTH * HEIGHT;
const BUFFERS: usize = 4;
const FILM_BUFFERS: usize = 3;
/// The longest that a picture is waited for
const LIMIT: Micros = Micros::from_millis(500);

/// Who has each buffer: one is being filled, the scaler has the address of the next, one may be ready, and the app may
/// hold one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Turns {
    filling: usize,
    next: usize,
    ready: Option<usize>,
    held: Option<usize>,
}
impl Turns {
    /// A picture is complete: gives the buffer for the one after the next.
    fn filled(&mut self) -> usize {
        self.ready = Some(self.filling);
        self.filling = self.next;
        let taken = [self.ready, self.held, Some(self.filling)];
        self.next = (0..BUFFERS).find(|b| !taken.contains(&Some(*b))).unwrap_or(0);
        self.next
    }
    /// The app takes the last picture and gives the one before back.
    fn take(&mut self) -> Option<usize> {
        let b = self.ready.take()?;
        self.held = Some(b);
        Some(b)
    }
}

/// A photo on its way from the scaler to the memory.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Photo {
    None,
    /// Wanted, at this address
    Asked(usize),
    /// The scaler has the address; the picture after the one that is coming goes there
    Given,
    /// The picture that is coming goes there
    Coming,
    Done,
}

/// Who has each buffer of a film: the last whole picture replaces one that nobody has taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Reel {
    filling: Option<usize>,
    next: Option<usize>,
    ready: Option<usize>,
    held: Option<usize>,
}
impl Reel {
    /// A picture is complete: gives the buffer for the one after the next, or none if there is none free.
    fn filled(&mut self) -> Option<usize> {
        self.ready = self.filling.or(self.ready);
        self.filling = self.next;
        let taken = [self.ready, self.held, self.filling];
        self.next = (0..FILM_BUFFERS).find(|b| !taken.contains(&Some(*b)));
        self.next
    }
}

/// What the interrupt handlers share with the app.
struct Shared {
    live: Live,
    turns: Turns,
    /// While a film is made: whose turn it is, and the buffers' addresses
    film: Option<(Reel, [usize; FILM_BUFFERS])>,
    /// Addresses of the first pixel of a live picture in each buffer
    buffers: [usize; BUFFERS],
    photo: Photo,
    /// Pictures that the image processor has seen, and that the scaler has finished
    seen: u32,
    finished: u32,
}
static SHARED: Mutex<RefCell<Option<Shared>>> = Mutex::new(RefCell::new(None));

fn shared<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    critical_section::with(|cs| f(SHARED.borrow_ref_mut(cs).as_mut().expect("set by Sensor::new")))
}

/// The image processor's interrupt.
fn seen() {
    let flags = FLAGS.read();
    FLAGS.write(flags);
    FLAGS2.write(FLAGS2.read());
    if flags & PICTURE != 0 {
        shared(|s| s.seen = s.seen.wrapping_add(1));
    }
}

/// The scaler's interrupt, at the end of a picture. The scaler already has the address for the next one: those set now
/// are for the one after it.
fn finished() {
    shared(|s| {
        if !s.live.flags().end_of_picture() {
            return;
        }
        s.finished = s.finished.wrapping_add(1);
        let next = s.turns.filled();
        // SAFETY: the buffers live until the scaler has stopped (`Sensor::stop`), and the app does not hold this one;
        // the photo's memory is kept until `Done` (`Sensor::take_photo`)
        unsafe {
            s.live.set_target(Some(s.buffers[next] as *mut u16));
            match s.photo {
                Photo::Asked(to) => {
                    s.live.set_whole_target(Some(to as *mut u16));
                    s.photo = Photo::Given;
                }
                Photo::Given => {
                    s.live.set_whole_target(None);
                    s.photo = Photo::Coming;
                }
                Photo::Coming => s.photo = Photo::Done,
                Photo::None | Photo::Done => {
                    if let Some((reel, buffers)) = &mut s.film {
                        let next = reel.filled();
                        s.live.set_whole_target(next.map(|b| buffers[b] as *mut u16));
                    }
                }
            }
        }
    })
}

/// Before another program takes the memory over, with interrupts off: no more pictures, at once.
#[cfg(target_os = "none")]
fn abandon() {
    MIPI_CTRL.clear(1);
    critical_section::with(|cs| {
        if let Ok(mut s) = SHARED.borrow(cs).try_borrow_mut() {
            if let Some(s) = s.as_mut() {
                s.live.stop();
            }
        }
    })
}

/// Memory for the image processor's measurements, which nobody reads: it has 0x400 bytes for each in the stock firmware.
#[repr(C, align(64))]
struct Measurements([u32; 512]);
static mut MEASUREMENTS: Measurements = Measurements([0; 512]);

/// The image sensor. In `h.sensor`. It uses the heap from [`Sensor::start`] to [`Sensor::stop`]: 600 KiB.
pub struct Sensor {
    codec: Codec,
    /// High, as the stock firmware sets it at start: its device `cmos-sensor`
    _pin: Output,
    on: Option<On>,
    mains: Mains,
    exposure: Option<Exposure>,
    balance: Option<Balance>,
}

/// While pictures come.
struct On {
    size: Size,
    buffers: [Box<Rows>; BUFFERS],
    film: Option<[Pixels; FILM_BUFFERS]>,
    /// The exposure's product, and the balance, as they are now
    product: u32,
    balance: Balance,
    /// Pictures taken by the app
    taken: u32,
}

/// The pictures between two corrections: the sensor needs two to follow
const PACE: u32 = 4;

impl Sensor {
    pub(crate) fn new(
        scaler: peripherals::Scaler1,
        codec: peripherals::Codec0,
        // The tokens of what the table sets
        _: (peripherals::Cdsp, peripherals::Mipi),
        pin: Output,
    ) -> Sensor {
        // The stock firmware may have left pictures coming, into memory that is now ours
        let live = Live::new(scaler);
        MIPI_CTRL.clear(1);
        let s = Shared {
            live,
            turns: Turns::default(),
            film: None,
            buffers: [0; BUFFERS],
            photo: Photo::None,
            seen: 0,
            finished: 0,
        };
        critical_section::with(|cs| SHARED.borrow(cs).replace(Some(s)));
        Sensor {
            codec: Codec::new(codec),
            _pin: pin,
            on: None,
            mains: Mains::Hz50,
            exposure: None,
            balance: None,
        }
    }

    /// Switches the sensor on and waits for its first pictures: about 0.2 s. If it is on already, starts again.
    pub fn start(&mut self, i2c: &mut I2c, size: Size) -> Result<(), Error> {
        self.stop(i2c);
        let mut buffers = Vec::new();
        buffers.try_reserve_exact(BUFFERS).map_err(|_| Error::NoMemory)?;
        // `Rows::new` cannot fail, so ask first
        image::Pixels::new(BUFFERS * PIXELS + 1024).map_err(|_| Error::NoMemory)?;
        (0..BUFFERS).for_each(|_| buffers.push(Rows::new()));
        let Ok(mut buffers) = <[Box<Rows>; BUFFERS]>::try_from(buffers) else {
            return Err(Error::NoMemory);
        };
        let first = buffers.each_mut().map(|b| b.0[size.above()..].as_mut_ptr() as usize);
        // The bars must be in the memory, and nothing of the buffers in the cache
        cache::drain();
        let started = self.switch_on(i2c, size).and_then(|()| {
            shared(|s| {
                (s.turns, s.buffers, s.photo) = (Turns::default(), first, Photo::None);
                let (width, height) = size.photo();
                s.live.start(width, height, WIDTH, size.lines());
                // SAFETY: as in `finished`
                unsafe { s.live.set_target(Some(first[0] as *mut u16)) };
            });
            interrupt::listen(Irq::Scaler1, finished);
            // The first may have begun before the address was set
            let from = shared(|s| s.finished);
            wait_until(LIMIT, || shared(|s| s.finished.wrapping_sub(from)) >= 2).map_err(|_| Error::NoPictures)?;
            shared(|s| s.turns.ready = None);
            Ok(())
        });
        let balance = self.balance.unwrap_or(auto::DAYLIGHT);
        self.on = Some(On {
            size,
            buffers,
            film: None,
            product: self.exposure.map_or(auto::FIRST, product),
            balance,
            taken: 0,
        });
        if started.is_err() {
            self.stop(i2c);
        }
        started
    }

    /// The sensor, MIPI and the image processor, in the stock firmware's order.
    fn switch_on(&mut self, i2c: &mut I2c, size: Size) -> Result<(), Error> {
        #[cfg(target_os = "none")]
        crate::exec::before_leaving(abandon);
        play(stock::START);
        let to = core::ptr::addr_of!(MEASUREMENTS) as *const u8;
        MEASURED_A.write(mem::low_address(to));
        MEASURED_B.write(mem::low_address(to.wrapping_add(0x400)));
        interrupt::listen(Irq::Cdsp, seen);
        play(stock::LET_IN);
        sleep(Micros::from_millis(20));
        for (register, value) in stock::SENSOR {
            i2c.write(ADDRESS, &[*register, *value]).map_err(|_| Error::NoSensor)?;
        }
        let exposure = self.exposure.unwrap_or(Exposure::of(auto::FIRST, self.mains));
        expose(i2c, exposure).map_err(|_| Error::NoSensor)?;
        const INPUT_ON: u32 = 2 << 4;
        INPUT_CTRL.modify(|v| v & !(3 << 4) | INPUT_ON);
        let from = shared(|s| s.seen);
        wait_until(LIMIT, || shared(|s| s.seen.wrapping_sub(from)) >= 2).map_err(|_| Error::NoPictures)?;
        play(stock::ADJUST);
        play(match size {
            Size::Middle => stock::CROP,
            Size::Whole => WHOLE,
        });
        balance_gains(self.balance.unwrap_or(auto::DAYLIGHT));
        Ok(())
    }

    /// The next live picture, 320 x 240, for [`crate::screen::Screen::show_rows`]. Waits for it if there is no new one
    /// since the last call; pictures that come while the app does something else are dropped. The app may draw on it.
    ///
    /// The exposure and the white balance follow the pictures here, but for those set by hand.
    pub fn next_frame(&mut self, i2c: &mut I2c) -> Result<&mut Rows, TimedOut> {
        // What the app has drawn on the last one must not come after the scaler's pixels
        cache::drain();
        let on = self.on.as_mut().ok_or(TimedOut)?;
        let mut taken = None;
        wait_until(LIMIT, || {
            taken = shared(|s| s.turns.take());
            taken.is_some()
        })?;
        let buffer = taken.ok_or(TimedOut)?;
        let on_size = on.size;
        cache::invalidate(&*on.buffers[buffer], core::mem::size_of::<Rows>());
        on.taken += 1;
        if on.taken.is_multiple_of(PACE) {
            self.follow(i2c, buffer, on_size);
        }
        let on = self.on.as_mut().ok_or(TimedOut)?;
        Ok(&mut on.buffers[buffer])
    }

    /// Corrects the exposure and the white balance after a picture.
    fn follow(&mut self, i2c: &mut I2c, buffer: usize, size: Size) {
        let Some(on) = self.on.as_mut() else { return };
        let picture = &on.buffers[buffer].0[size.above()..][..size.lines() * WIDTH];
        let m = auto::measure(picture);
        if self.balance.is_none() {
            let next = auto::next_balance(on.balance, &m);
            if next != on.balance {
                on.balance = next;
                balance_gains(next);
            }
        }
        if self.exposure.is_none() {
            let next = auto::next_product(on.product, &m);
            // If the sensor does not take it, the pictures go on, and the next correction tries again
            if next != on.product && expose(i2c, Exposure::of(next, self.mains)).is_ok() {
                on.product = next;
            }
        }
    }

    /// Takes a photo in the size given to [`Sensor::start`], and gives it as a JPEG file. `quality` goes from 1 to 100.
    /// The live pictures go on. While it works it needs 1.5 bytes of the heap for each pixel, and the same again in the
    /// worst case. Not while a film is made: [`image::Error::TimedOut`].
    pub fn take_photo(&mut self, quality: u8) -> Result<Vec<u8>, image::Error> {
        let on = self.on.as_ref().ok_or(TimedOut)?;
        if on.film.is_some() {
            return Err(image::Error::TimedOut);
        }
        let size = on.size.photo();
        let mut pixels = Pixels::new(Format::Gp420.len(size.0, size.1))?;
        cache::drain();
        let to = pixels.as_mut_slice().as_mut_ptr() as usize;
        shared(|s| s.photo = Photo::Asked(to));
        let done = wait_until(LIMIT, || shared(|s| s.photo == Photo::Done));
        if done.is_err() {
            // The scaler may still be about to write there
            self.halt();
            return Err(image::Error::TimedOut);
        }
        shared(|s| s.photo = Photo::None);
        image::compress(&mut self.codec, &pixels, size, quality)
    }

    /// From now on every picture is kept for [`Sensor::film_picture`] too, until [`Sensor::stop_film`] or
    /// [`Sensor::stop`]. It takes 4.5 bytes of the heap for each pixel. The live pictures go on.
    pub fn start_film(&mut self) -> Result<(), image::Error> {
        self.stop_film();
        let on = self.on.as_mut().ok_or(TimedOut)?;
        let (width, height) = on.size.photo();
        let len = Format::Gp420.len(width, height);
        let film = on
            .film
            .insert([Pixels::new(len)?, Pixels::new(len)?, Pixels::new(len)?]);
        cache::drain();
        let buffers = film.each_mut().map(|p| p.as_mut_slice().as_mut_ptr() as usize);
        // The addresses are given at the end of the next picture (`finished`)
        shared(|s| s.film = Some((Reel::default(), buffers)));
        Ok(())
    }
    /// The next picture of a film, as a JPEG file in the size given to [`Sensor::start`]. Waits for it if there is no new
    /// one. If the app is slower than the pictures, it gets the last one, and those before are left out.
    pub fn film_picture(&mut self, quality: u8) -> Result<Vec<u8>, image::Error> {
        let on = self.on.as_ref().ok_or(TimedOut)?;
        let film = on.film.as_ref().ok_or(TimedOut)?;
        let mut taken = None;
        wait_until(LIMIT, || {
            taken = shared(|s| {
                let (reel, _) = s.film.as_mut()?;
                reel.held = reel.ready.take();
                reel.held
            });
            taken.is_some()
        })?;
        let pixels = &film[taken.ok_or(TimedOut)?];
        let file = image::compress(&mut self.codec, pixels, on.size.photo(), quality);
        shared(|s| {
            if let Some((reel, _)) = &mut s.film {
                reel.held = None;
            }
        });
        file
    }
    /// Ends the film, and frees its memory.
    pub fn stop_film(&mut self) {
        if self.on.as_ref().is_none_or(|on| on.film.is_none()) {
            return;
        }
        let from = shared(|s| {
            s.film = None;
            // SAFETY: nowhere
            unsafe { s.live.set_whole_target(None) };
            s.finished
        });
        // The picture under way still goes to the old address
        let ended = wait_until(LIMIT, || shared(|s| s.finished.wrapping_sub(from)) >= 2);
        match &mut self.on {
            Some(on) if ended.is_ok() => on.film = None,
            _ => self.halt(),
        }
    }

    /// Sets the exposure by hand; `None`: by the pictures again.
    pub fn set_exposure(&mut self, i2c: &mut I2c, exposure: Option<Exposure>) -> Result<(), I2cError> {
        self.exposure = exposure;
        if let (Some(e), Some(on)) = (exposure, self.on.as_mut()) {
            on.product = product(e);
            expose(i2c, e)?;
        }
        Ok(())
    }
    /// Sets the gains of red and blue by hand; `None`: by the pictures again.
    pub fn set_balance(&mut self, balance: Option<Balance>) {
        self.balance = balance;
        if let (Some(b), Some(on)) = (balance, self.on.as_mut()) {
            on.balance = b;
            balance_gains(b);
        }
    }
    /// Which lamps the exposure must fit; 50 Hz at first.
    pub fn set_mains(&mut self, mains: Mains) {
        self.mains = mains;
    }
    /// The exposure and the white balance as they are now, if the sensor is on.
    pub fn settings(&self) -> Option<(Exposure, Balance)> {
        let on = self.on.as_ref()?;
        let e = self.exposure.unwrap_or(Exposure::of(on.product, self.mains));
        Some((e, on.balance))
    }

    /// Switches the sensor off, and frees its memory.
    pub fn stop(&mut self, i2c: &mut I2c) {
        if self.on.is_some() {
            self.halt();
            // Asleep, as at the beginning of its table
            let _ = i2c.write(ADDRESS, &[0x12, 0x44]);
        }
    }
    /// Lets no more pictures come, and frees the memory.
    fn halt(&mut self) {
        if self.on.is_none() {
            return;
        }
        // Nothing more is written once a picture has ended with these
        let from = shared(|s| {
            interrupt::ignore(Irq::Scaler1);
            s.film = None;
            // SAFETY: nowhere
            unsafe {
                s.live.set_target(None);
                s.live.set_whole_target(None);
            }
            s.live.flags();
            s.seen
        });
        let end = || shared(|s| s.live.flags().end_of_picture() || s.seen.wrapping_sub(from) > 2);
        let _ = wait_until(Micros::from_millis(150), end);
        shared(|s| {
            s.live.stop();
            s.photo = Photo::None;
        });
        interrupt::ignore(Irq::Cdsp);
        MIPI_CTRL.clear(1);
        self.on = None;
    }
}

impl Drop for Sensor {
    /// Its buffers go back to the heap, and the scaler must no longer write there.
    fn drop(&mut self) {
        self.halt();
    }
}

/// The sensor's registers `0xC0` on hold others until `0x1F` tells it to take them, all for one picture.
fn expose(i2c: &mut I2c, e: Exposure) -> Result<(), I2cError> {
    let [high, low] = e.lines.to_be_bytes();
    let settings = [0x01, low, 0x02, high, 0x00, e.gain_register()];
    for (register, value) in (0xC0..).zip(settings) {
        i2c.write(ADDRESS, &[register, value])?;
    }
    i2c.write(ADDRESS, &[0x1F, 0x80])
}

fn product(e: Exposure) -> u32 {
    e.lines as u32 * e.gain as u32
}

fn balance_gains(b: Balance) {
    const GAIN: u32 = 0x1FF;
    for (reg, gain) in [(RED_GAIN, b.red), (BLUE_GAIN, b.blue)] {
        reg.modify(|v| v & !GAIN | gain as u32 & GAIN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_has_the_last_picture() {
        let mut r = Reel::default();
        assert_eq!((r.filled(), r.ready), (Some(0), None));
        // The picture that was coming when the film began went nowhere
        assert_eq!((r.filled(), r.ready), (Some(1), None));
        assert_eq!((r.filled(), r.ready), (Some(2), Some(0)));
        // Not taken: the newer one replaces it
        assert_eq!((r.filled(), r.ready), (Some(0), Some(1)));
        r.held = r.ready.take();
        assert_eq!((r.filled(), r.ready), (None, Some(2)));
        // One is held and one is ready: the ready one is replaced, and then there is a picture with no buffer
        assert_eq!((r.filled(), r.ready), (Some(2), Some(0)));
        assert_eq!((r.filled(), r.ready), (None, Some(0)));
        r.held = None;
        assert_eq!((r.filled(), r.ready), (Some(0), Some(2)));
    }

    /// Whatever the order of pictures and of the app, no buffer has two owners.
    #[test]
    fn buffers_take_turns() {
        let mut t = Turns::default();
        assert_eq!(t.take(), None);
        // Both addresses are the first buffer's until the first picture has ended: `Sensor::start` waits for two
        (t.filled(), t.filled());
        t.ready = None;
        let mut last = None;
        for i in 0..200u32 {
            if i.wrapping_mul(2_654_435_761) >> 30 != 0 {
                let (was, given) = (t.filling, t.next);
                let next = t.filled();
                assert_eq!((t.ready, t.filling), (Some(was), given));
                assert!(![Some(was), Some(given), t.held].contains(&Some(next)));
                last = Some(was);
            } else if let Some(b) = t.take() {
                assert_eq!((Some(b), t.ready), (last, None));
            }
            assert!(t.ready != Some(t.filling) && t.held != Some(t.filling));
            assert!(t.ready != Some(t.next) && t.held != Some(t.next) && t.filling != t.next);
            assert!(t.ready.is_none() || t.ready != t.held);
        }
    }
}
