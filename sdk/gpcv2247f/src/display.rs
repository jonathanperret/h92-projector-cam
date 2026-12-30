//! The display controller: sends pictures from memory to a panel on an 8-bit bus (`soc/display.md`). The panel's own
//! set-up is the board's business.
use crate::interrupt::{self, Irq};
use crate::regs::int::R_INT_KECON;
use crate::regs::ppu::*;
use crate::regs::system::SYSTEM_74;
use crate::time::{wait_until, Instant, Micros};
use crate::{cache, mem, peripherals, TimedOut};
use core::cell::Cell;
use critical_section::{CriticalSection, Mutex};

const SENT: u32 = 1 << 19;
/// Memory mode, one picture for each start; speed and polarity as in the stock firmware
const ONE_PICTURE: u32 = 0x20D4;
const START: u32 = 1;
/// As in the stock firmware. With 0 the controller sends zeros in place of the picture.
const ENABLE: u32 = 0x100_0080;
/// A picture takes 16.03 ms, and may wait 20.10 ms for the refresh.
const PICTURE: Micros = Micros(60_000);
/// Longer than the time between two refreshes
const NO_REFRESH: Micros = Micros(25_000);

/// External line 0, the refresh of a first panel: on, at the rise of its pin, as in the stock firmware; and its flag. Those of
/// line 1, for a second panel, are one bit further
const LINE_0: u32 = 0x9;
const LINE_0_FLAG: u32 = 1 << 6;
/// The line that the pictures follow, 0 or 1
static LINE: Mutex<Cell<u32>> = Mutex::new(Cell::new(0));

/// Address of the picture that waits for the refresh, and since when.
static WAITING: Mutex<Cell<Option<(u32, Instant)>>> = Mutex::new(Cell::new(None));
/// The picture last started, until its end was seen; 0 for none
static STARTED: Mutex<Cell<u32>> = Mutex::new(Cell::new(0));
/// The picture last given to [`Display::send`], and the one that goes in its place, by [`cover`]; 0 for none
static GIVEN: Mutex<Cell<u32>> = Mutex::new(Cell::new(0));
static COVER: Mutex<Cell<u32>> = Mutex::new(Cell::new(0));

/// The panel begins a refresh. A picture is sent faster than the panel shows it, so one that starts now stays ahead,
/// and no picture is shown half old, half new.
fn refresh() {
    listen_to_line();
    start_waiting(Micros(0));
}

/// Clears the flags of both lines: that of the other comes too, though it is off.
fn listen_to_line() {
    let line = critical_section::with(|cs| LINE.borrow(cs).get());
    R_INT_KECON.write(LINE_0 << line | LINE_0_FLAG | LINE_0_FLAG << 1);
}

/// Starts the picture that has waited for `least`.
fn start_waiting(least: Micros) {
    critical_section::with(|cs| {
        let waiting = WAITING.borrow(cs);
        if waiting.get().is_none() || on_its_way(cs) != 0 || !R_TFT2_CTRL.any(!START) {
            return;
        }
        if let Some((given, _)) = waiting.get().filter(|(_, since)| since.elapsed() >= least) {
            waiting.set(None);
            let address = match COVER.borrow(cs).get() {
                0 => given,
                cover => cover,
            };
            STARTED.borrow(cs).set(address);
            R_TV_FBI_ADDR.write(address);
            R_PPU_IRQ_STATUS.write(SENT);
            R_TFT2_CTRL.set(START);
        }
    })
}

/// The address of the picture that is being sent, or 0.
fn on_its_way(cs: CriticalSection) -> u32 {
    let started = STARTED.borrow(cs);
    if started.get() != 0 && R_PPU_IRQ_STATUS.any(SENT) {
        started.set(0);
    }
    started.get()
}

/// Shows `picture`, RGB565, in the place of all that the [`Display`]'s owner sends, who notices nothing; with `None`, the
/// owner's last picture comes back. Can be called in an interrupt: the change is on the panel after its next refresh.
///
/// # Safety
/// `picture` must have all its pixels, and must stay until another call of this function has changed it and
/// [`is_sending`] says no.
pub unsafe fn cover(picture: Option<*const u16>) {
    cache::drain();
    critical_section::with(|cs| {
        COVER.borrow(cs).set(picture.map_or(0, mem::bus_address));
        let (given, waiting) = (GIVEN.borrow(cs).get(), WAITING.borrow(cs));
        if waiting.get().is_none() && (given != 0 || picture.is_some()) {
            waiting.set(Some((given, Instant::now())));
        }
    })
}

/// Whether the controller still reads this picture.
pub fn is_sending(picture: *const u16) -> bool {
    critical_section::with(|cs| on_its_way(cs) == mem::bus_address(picture))
}

/// Nothing is read from the memory any more when this returns: before another program starts, whoever has the
/// [`Display`]. A picture that waits is dropped, one on its way is finished.
pub fn finish() {
    critical_section::with(|cs| WAITING.borrow(cs).set(None));
    // It has been 1 since the last picture's end; if there never was one, the limit is all that is lost
    let _ = wait_until(Micros(17_000), || R_PPU_IRQ_STATUS.any(SENT));
}

pub struct Display {
    _token: peripherals::Display,
    /// Pictures start with the panel's refresh
    in_step: bool,
}

impl Display {
    /// The controller lets go of the pins until [`Display::start`].
    pub fn new(token: peripherals::Display) -> Display {
        critical_section::with(|cs| {
            WAITING.borrow(cs).set(None);
            for address in [&STARTED, &GIVEN, &COVER] {
                address.borrow(cs).set(0);
            }
        });
        // Off after a reset; the stock firmware sets them before its first picture
        SYSTEM_74.set(0xC0);
        R_PPU_ENABLE.write(ENABLE);
        R_PPU_IRQ_EN.write(0);
        PPU_3C8.clear(1 << 13);
        R_TFT2_CTRL.write(0);
        R_PPU_IRQ_STATUS.write(!0);
        critical_section::with(|cs| LINE.borrow(cs).set(0));
        listen_to_line();
        interrupt::ignore(Irq::External1);
        interrupt::listen(Irq::External0, refresh);
        Display {
            _token: token,
            in_step: true,
        }
    }
    /// Takes the pins, for pictures of `lines` lines of `columns` pixels, in the panel's own directions.
    pub fn start(&mut self, columns: u32, lines: u32) {
        R_TFT2_V_PERIOD.write(columns - 1);
        R_TFT2_VS_WIDTH.write(2);
        R_TFT2_V_START.write(1);
        R_TFT2_H_PERIOD.write(lines - 1);
        R_TFT2_HS_WIDTH.write(2);
        R_TFT2_H_START.write(1);
        R_TFT2_LINE_RGB_ORDER.write(0);
        R_TFT2_CTRL.write(ONE_PICTURE);
    }
    /// Lets go of the pins, once the picture on its way is sent.
    pub fn stop(&mut self) {
        let _ = self.wait();
        R_TFT2_CTRL.write(0);
    }
    /// Whether pictures wait for the panel's refresh, 49.76 times a second; they do at first. Otherwise up to 62 a
    /// second are sent, of which the panel shows parts.
    pub fn set_in_step(&mut self, on: bool) {
        self.in_step = on;
    }
    /// Chooses the panel whose refresh the pictures wait for: that of external line 0, as at first, or of line 1.
    pub fn follow_second(&mut self, second: bool) {
        critical_section::with(|cs| {
            let lines = [Irq::External0, Irq::External1];
            // The other must be masked: whether its flag gives an interrupt while the line is off is not known
            interrupt::ignore(lines[!second as usize]);
            LINE.borrow(cs).set(second as u32);
            listen_to_line();
            interrupt::listen(lines[second as usize], refresh);
        });
    }
    /// Whether a picture is on its way, or waits for the refresh.
    pub fn busy(&self) -> bool {
        // Without a signal from the panel the picture goes out all the same, only later
        start_waiting(NO_REFRESH);
        critical_section::with(|cs| WAITING.borrow(cs).get().is_some() || on_its_way(cs) != 0)
    }
    /// Waits until the last picture is sent.
    pub fn wait(&mut self) -> Result<(), TimedOut> {
        let r = wait_until(PICTURE, || !self.busy());
        if r.is_err() {
            // Its end will not come: the next one must not wait for it
            critical_section::with(|cs| {
                WAITING.borrow(cs).set(None);
                STARTED.borrow(cs).set(0);
            });
        }
        r
    }
    /// Sends a picture, RGB565, after the one on its way. Returns before it is sent.
    ///
    /// # Safety
    /// `picture` must have all its pixels, and must stay until the picture is sent.
    pub unsafe fn send(&mut self, picture: *const u16) -> Result<(), TimedOut> {
        self.wait()?;
        cache::drain();
        let waiting = (mem::bus_address(picture), Instant::now());
        critical_section::with(|cs| {
            GIVEN.borrow(cs).set(waiting.0);
            WAITING.borrow(cs).set(Some(waiting));
        });
        if !self.in_step {
            start_waiting(Micros(0));
        }
        Ok(())
    }
}

/// A random number of 15 bits, a new one at each call: the generator that the stock firmware's games use.
pub fn random() -> u32 {
    R_RANDOM0.read()
}
