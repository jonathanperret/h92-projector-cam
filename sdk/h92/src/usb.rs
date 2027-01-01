//! The USB socket: the link to our tools on the computer, a serial port, a disk, or any device that
//! a class of the crate [`usb_device`] makes. One of them at a time.
//!
//! **Every app starts with the link**, which the start-up connects before `main`. The computer can
//! then read what the app prints, send it text, look at its screen, press its buttons and end it:
//! `tools/usb_link.py`, `tools/remote.py`, `tools/run_app.py`. The app needs to do nothing for it.
//!
//! ```ignore
//! println!("also on the computer");
//! let mut buffer = [0; 64];
//! let n = h.usb.read(&mut buffer);        // text from the computer
//! ```
//!
//! [`Usb::serial`] and [`Usb::bus`] end the link and start a device of their own: the computer sees
//! one device go and another come. [`Usb::disk`] takes the place of the link or the serial port,
//! and gives it back.
//!
//! ```ignore
//! let mut serial = h.usb.serial();
//! h92::usb::print_too(true);
//! println!("also on the computer");
//! let mut buffer = [0; 64];
//! let n = serial.read(&mut buffer);
//! serial.write(&buffer[..n]);
//! ```
//!
//! **Loading the next app without touching the camera**: a computer brings the loader by a request
//! of the link, or by opening the serial port at 1200 bauds and closing it, see
//! [`restart_to_loader`].
//!
//! For a firmware, which a computer should always reach:
//!
//! ```ignore
//! h.usb.connect();                        // when a cable comes; done at the start-up
//! if h92::usb::is_connected() { .. }      // a computer, not a charger
//! h.usb.disk(&mut h.card, end);           // instead of the link, which comes back after it
//! h.usb.stop();                           // when the cable has gone
//! h92::usb::restart_to_download_mode();   // to repair the flash
//! ```
//!
//! The camera identifies itself as `1209:0001`, the pair that [pid.codes](https://pid.codes/1209/0001/) keeps for tests
//! of one's own: a device that is given to others needs its own.
use crate::Micros;
use alloc::boxed::Box;
use core::cell::{Cell, RefCell};
use core::fmt::{self, Arguments, Write};
use critical_section::Mutex;
use gpcv2247f::interrupt::{self, Irq};
use gpcv2247f::time::Instant;
use gpcv2247f::{peripherals, usb as driver};
use usb_device::bus::UsbBusAllocator;
use usb_device::device::{StringDescriptors, UsbDevice, UsbDeviceBuilder, UsbDeviceState, UsbVidPid};
use usbd_serial::SerialPort;

mod composite;
mod disk;
mod link;
mod loader;
mod pictures;
mod sound;

pub use disk::{Blocks, DiskEnd};
pub use driver::{disconnect, Speed, Usb as Bus};
#[cfg(target_os = "none")]
pub(crate) use loader::{crc32, run as run_loader};
pub use pictures::{Pictures, State};
pub use usb_device;

/// For tests of one's own: <https://pid.codes/1209/0001/>
pub const TEST_ID: UsbVidPid = UsbVidPid(0x1209, 0x0001);

/// What waits for the computer: a few screens of text
const QUEUE: usize = 4096;
/// Of the device that [`Usb::connect`] makes
const SPEED: Speed = Speed::Full;
type Port = SerialPort<'static, Bus, [u8; 512], [u8; 128]>;

struct Device {
    /// The address of `device`'s bus, on the heap: freed after the two that use it
    bus: usize,
    device: UsbDevice<'static, Bus>,
    port: Port,
    out: Ring,
    /// The computer had the port open at the last look
    open: bool,
    restart_at: Option<Instant>,
}
static DEVICE: Mutex<RefCell<Option<Device>>> = Mutex::new(RefCell::new(None));
static PRINT_TOO: Mutex<core::cell::Cell<bool>> = Mutex::new(core::cell::Cell::new(false));

/// The socket. One thing at a time can be behind it.
pub struct Usb {
    token: Option<peripherals::Usb>,
}

impl Usb {
    pub(crate) fn new(token: peripherals::Usb) -> Usb {
        Usb { token: Some(token) }
    }

    /// The bus for the classes of [`usb_device`], once: `None` if it was taken before. The link
    /// ends. The app must call `UsbDevice::poll` often, or from the interrupt `Irq::Usb`.
    pub fn bus(&mut self, speed: Speed) -> Option<UsbBusAllocator<Bus>> {
        let bus = self.take_bus(speed)?;
        critical_section::with(|cs| OF_THE_APP.borrow(cs).set(true));
        Some(bus)
    }
    fn take_bus(&mut self, speed: Speed) -> Option<UsbBusAllocator<Bus>> {
        self.end_link();
        Some(UsbBusAllocator::new(Bus::new(self.token.take()?, speed)))
    }

    /// The link of every app makes way for another device.
    fn end_link(&mut self) {
        if composite::stop() {
            self.is_free();
        }
    }

    /// Connects the link, one device that works in the interrupt from then on. Every app starts
    /// with it, so this is only needed after [`Usb::stop`]. Does nothing if it is connected
    /// already.
    ///
    /// # Panics
    /// If [`Usb::bus`] or [`Usb::serial`] was called before, and [`Usb::stop`] was not.
    pub fn connect(&mut self) {
        if composite::with(|_| ()).is_none() {
            let bus = self.take_bus(SPEED).expect("USB is in use");
            composite::start(bus, SPEED, None);
        }
    }
    /// Connects again at high speed, the link with an endpoint for pictures beside it: see [`Pictures`]. Until the app
    /// ends.
    ///
    /// # Panics
    /// If [`Usb::bus`] or [`Usb::serial`] was called before, and [`Usb::stop`] was not.
    pub fn pictures(&mut self) -> Pictures {
        let bus = self.take_bus(Speed::High).expect("USB is in use");
        composite::start(bus, Speed::High, Some(pictures::function));
        // The controller writes to the memory by itself
        #[cfg(target_os = "none")]
        crate::exec::before_leaving(pictures::stop);
        Pictures(())
    }
    /// Takes what a program on the computer has sent to the app, up to the length of `to`; 0 if nothing has come.
    pub fn read(&mut self, to: &mut [u8]) -> usize {
        composite::with(|d| d.functions.link.received().take(to)).unwrap_or(0)
    }

    /// Makes the camera a serial port (CDC-ACM), which needs no driver on the computer. The link
    /// ends. The port works in the interrupt from then on. Takes a quarter of a second the first
    /// time.
    ///
    /// # Panics
    /// If [`Usb::bus`] was called before.
    pub fn serial(&mut self) -> Serial {
        let running = critical_section::with(|cs| DEVICE.borrow(cs).borrow().is_some());
        if !running {
            let bus = self.take_bus(Speed::Full).expect("USB is in use");
            let bus = Box::into_raw(Box::new(bus));
            let address = bus as usize;
            // SAFETY: it lives until `stop`, which drops all that uses it first
            let bus: &'static UsbBusAllocator<Bus> = unsafe { &*bus };
            let port = SerialPort::new_with_store(bus, [0; 512], [0; 128]);
            let device = identity(bus, "H92 projector camera").composite_with_iads().build();
            critical_section::with(|cs| {
                *DEVICE.borrow(cs).borrow_mut() = Some(Device {
                    bus: address,
                    device,
                    port,
                    out: Ring::new(QUEUE),
                    open: false,
                    restart_at: None,
                });
            });
            interrupt::listen(Irq::Usb, serve);
        }
        Serial(())
    }

    /// Ends the link or the serial port, and leaves the bus. Whether there was one.
    /// [`Usb::connect`], [`Usb::serial`] and [`Usb::bus`] can then be called again; the [`Serial`]s
    /// of before do nothing, or serve the new port.
    pub fn stop(&mut self) -> bool {
        if composite::stop() {
            self.is_free();
            return true;
        }
        let Some(old) = critical_section::with(|cs| DEVICE.borrow(cs).borrow_mut().take()) else {
            return false;
        };
        interrupt::ignore(Irq::Usb);
        disconnect();
        let bus = old.bus;
        drop(old);
        // SAFETY: made by `Box::into_raw` in `serial`; device and port, which borrowed it, are gone
        drop(unsafe { Box::from_raw(bus as *mut UsbBusAllocator<Bus>) });
        self.is_free();
        true
    }
    /// The bus that [`Usb::bus`] gave is gone.
    fn is_free(&mut self) {
        critical_section::with(|cs| OF_THE_APP.borrow(cs).set(false));
        // SAFETY: the token was in it
        self.token = Some(unsafe { gpcv2247f::Peripherals::steal() }.usb);
    }
}

/// Whether a computer has set the camera up, with the link or the serial port: a charger never
/// does. A second or so after the cable or the call.
pub fn is_connected() -> bool {
    gpcv2247f::system::external_power() && {
        with(|d| d.configured()).unwrap_or(false) || composite::with(|d| d.configured()).unwrap_or(false)
    }
}

/// Who the camera says it is
fn identity<'a>(bus: &'a UsbBusAllocator<Bus>, product: &'static str) -> UsbDeviceBuilder<'a, Bus> {
    let texts = StringDescriptors::default()
        .manufacturer("H92 SDK")
        .product(product)
        .serial_number("H92");
    UsbDeviceBuilder::new(bus, TEST_ID)
        .strings(&[texts])
        .expect("one language")
        .max_packet_size_0(64)
        .expect("a size that exists")
        .self_powered(true)
}

/// Calls `f` with the device, unless there is none or it is at work: a message from a fault in the middle.
fn with<T>(f: impl FnOnce(&mut Device) -> T) -> Option<T> {
    critical_section::with(|cs| Some(f(DEVICE.borrow(cs).try_borrow_mut().ok()?.as_mut()?)))
}

/// The app itself polls the device: see [`Usb::bus`]
static OF_THE_APP: Mutex<Cell<bool>> = Mutex::new(Cell::new(false));
/// Nothing serves the computer any more, after a panic in the middle of it, or of an app with a device of its own.
#[cfg(target_os = "none")]
pub(crate) fn is_stuck() -> bool {
    composite::is_stuck() || critical_section::with(|cs| OF_THE_APP.borrow(cs).get())
}

pub(crate) fn serve() {
    composite::serve();
    with(|d| {
        while d.device.poll(&mut [&mut d.port]) {}
        d.watch_touch();
        d.pump();
    });
}

impl Device {
    fn configured(&self) -> bool {
        self.device.state() == UsbDeviceState::Configured
    }
    /// Gives the port what it takes of the text that waits.
    fn pump(&mut self) {
        // What the port kept, because something that has come was in the way
        let _ = self.port.flush();
        while self.configured() && !self.out.is_empty() {
            match self.port.write(self.out.front()) {
                Ok(n) => self.out.skip(n),
                Err(_) => return,
            }
        }
    }
    fn watch_touch(&mut self) {
        const TOUCH: u32 = 1200;
        let open = self.configured() && self.port.dtr();
        if core::mem::replace(&mut self.open, open) && !open && self.port.line_coding().data_rate() == TOUCH {
            // The computer has its answer by then
            self.restart_at = Some(Instant::now() + Micros::from_millis(100));
        }
    }
}

/// Every 10 ms, in the interrupt: a restart that the computer has asked for.
#[cfg_attr(not(target_os = "none"), allow(dead_code))] // called by the runtime
pub(crate) fn tick() {
    if let Some(go) = critical_section::with(|cs| LEAVING.borrow(cs).take()) {
        go()
    }
    composite::tick();
    let now = with(|d| d.restart_at.is_some_and(|t| Instant::now() >= t));
    if now == Some(true) {
        restart_to_loader()
    }
}

/// Text that waits; the newest pushes the oldest out.
struct Ring {
    bytes: Box<[u8]>,
    start: usize,
    len: usize,
}
impl Ring {
    fn new(size: usize) -> Ring {
        Ring {
            bytes: alloc::vec![0; size].into(),
            start: 0,
            len: 0,
        }
    }
    fn is_empty(&self) -> bool {
        self.len == 0
    }
    fn room(&self) -> usize {
        self.bytes.len() - self.len
    }
    fn push(&mut self, b: u8) {
        if self.room() == 0 {
            self.skip(1);
        }
        let end = (self.start + self.len) % self.bytes.len();
        self.bytes[end] = b;
        self.len += 1;
    }
    /// The oldest bytes, as far as they lie together
    fn front(&self) -> &[u8] {
        &self.bytes[self.start..(self.start + self.len).min(self.bytes.len())]
    }
    /// Moves the oldest to `to`: how many
    fn take(&mut self, to: &mut [u8]) -> usize {
        let mut n = 0;
        while n < to.len() && !self.is_empty() {
            let part = self.front();
            let len = part.len().min(to.len() - n);
            to[n..n + len].copy_from_slice(&part[..len]);
            self.skip(len);
            n += len;
        }
        n
    }
    fn skip(&mut self, n: usize) {
        let n = n.min(self.len);
        self.start = (self.start + n) % self.bytes.len();
        self.len -= n;
    }
}

/// The serial port. Nothing here ever waits for the computer.
pub struct Serial(());

impl Serial {
    /// Whether a program on the computer has the port open.
    pub fn is_open(&self) -> bool {
        with(|d| d.configured() && d.port.dtr()).unwrap_or(false)
    }
    /// Takes what has come, up to the length of `to`; 0 if nothing has. What is not taken waits: the computer cannot send
    /// more than about 500 bytes ahead.
    pub fn read(&mut self, to: &mut [u8]) -> usize {
        with(|d| d.port.read(to).unwrap_or(0)).unwrap_or(0)
    }
    /// Sends, or keeps for later, as much as there is room for. How much that was.
    pub fn write(&mut self, from: &[u8]) -> usize {
        let queue = |d: &mut Device| {
            let n = from.len().min(d.out.room());
            from[..n].iter().for_each(|b| d.out.push(*b));
            d.pump();
            n
        };
        with(queue).unwrap_or(0)
    }
    /// Bytes that [`Serial::write`] would take now.
    pub fn room(&self) -> usize {
        with(|d| d.out.room()).unwrap_or(0)
    }
}
/// For `write!`: an error if not all of it finds room.
impl Write for Serial {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        (self.write(s.as_bytes()) == s.len()).then_some(()).ok_or(fmt::Error)
    }
}

/// Whether `println!` goes to the computer too, once [`Usb::serial`] has been called. When nobody listens, the last 4
/// KiB wait.
pub fn print_too(on: bool) {
    critical_section::with(|cs| PRINT_TOO.borrow(cs).set(on));
}

pub(crate) fn print(args: Arguments) {
    struct Text<'a>(&'a mut Ring);
    impl Write for Text<'_> {
        fn write_str(&mut self, s: &str) -> fmt::Result {
            for b in s.bytes() {
                if b == b'\n' {
                    self.0.push(b'\r');
                }
                self.0.push(b);
            }
            Ok(())
        }
    }
    composite::with(|d| {
        let _ = Text(d.functions.link.printed()).write_fmt(args);
    });
    if critical_section::with(|cs| PRINT_TOO.borrow(cs).get()) {
        with(|d| {
            let _ = Text(&mut d.out).write_fmt(args);
            d.pump();
        });
    }
}

/// What the main program wants in its place, for the next tick
static LEAVING: Mutex<Cell<Option<WayOut>>> = Mutex::new(Cell::new(None));
type WayOut = fn() -> !;

/// Calls `go` in the interrupt of the tick, as when the computer asks for it, or here if the interrupts are off. After the
/// end of the connection nothing may use the controller, whose transceiver is off: with the interrupts on, the tick would.
fn from_the_tick(go: WayOut) -> ! {
    if interrupt::enabled() {
        critical_section::with(|cs| LEAVING.borrow(cs).set(Some(go)));
        // Ten ticks: then nobody comes for it
        gpcv2247f::time::sleep(Micros::from_millis(100));
        interrupt::disable();
    }
    go()
}

/// Leaves the app for a loader, where the computer can send the next app with `tools/run_app.py`, with nobody at the camera.
/// Which one depends on what the flash holds, all of which is checked first; it is only read.
///
/// - **The stock firmware**, whole and with its USB commands unlocked: a copy of it starts from RAM, as if the power button
///   were held, and shows its disk, never its webcam, which takes no app. Without a card that takes 7 seconds more.
/// - **Anything else**: the H92 SDK's own loader. It is part of every app, and needs neither the flash nor a card. The screen
///   says that it waits. The power button, or ten seconds without a cable, end it as an app ends.
///
/// An app that the H92 SDK's loader starts comes back to the same home as this one ([`crate::exec`]), with 0 as its state.
pub fn restart_to_loader() -> ! {
    from_the_tick(to_loader)
}
fn to_loader() -> ! {
    disconnect();
    #[cfg(target_os = "none")]
    {
        crate::sound::silence();
        crate::rt::start_stock_firmware();
    }
    to_own_loader()
}

/// Leaves the app for its home, as by [`crate::exec::leave`]. Without a home, or with a damaged one, that would restart the
/// chip, which can leave the camera switched off: then it is [`restart_to_loader`], so that the computer finds the camera again.
pub fn leave_for_home() -> ! {
    from_the_tick(to_home)
}
fn to_home() -> ! {
    #[cfg(target_os = "none")]
    if crate::exec::home_is_whole() {
        crate::exec::leave()
    }
    to_loader()
}

static HOME_WHEN_ASKED: Mutex<Cell<bool>> = Mutex::new(Cell::new(false));
/// From now on [`leave_for_home`] is also what happens when the computer asks the app to leave, not [`restart_to_loader`].
pub fn leave_for_home_when_asked() {
    critical_section::with(|cs| HOME_WHEN_ASKED.borrow(cs).set(true))
}
fn leave_as_asked() -> ! {
    if critical_section::with(|cs| HOME_WHEN_ASKED.borrow(cs).get()) {
        leave_for_home()
    }
    restart_to_loader()
}

/// The H92 SDK's own loader, whatever the flash holds: see [`restart_to_loader`].
pub fn start_own_loader() -> ! {
    from_the_tick(to_own_loader)
}
fn to_own_loader() -> ! {
    disconnect();
    #[cfg(target_os = "none")]
    crate::rt::start_loader();
    #[cfg(not(target_os = "none"))]
    crate::restart()
}

/// Leaves the app for the download mode of the BootROM, `1b3f:8006`, where `tools/write_flash.py` repairs the flash without
/// opening the case. This writes nothing. The way out is to switch the camera off. The last picture stays on the screen.
/// A first stage without this crate calls `gpcv2247f::bootrom::usb_mode` itself.
pub fn restart_to_download_mode() -> ! {
    from_the_tick(to_download_mode)
}
fn to_download_mode() -> ! {
    #[cfg(target_os = "none")]
    crate::rt::download_mode();
    #[cfg(not(target_os = "none"))]
    crate::restart()
}

/// The download mode for so many seconds, then the app goes on: for trials, see `examples/download_mode.rs`. Nothing else may use
/// USB, sound, a timer or a card at the time. If a part of it stops for 3 s, it ends there and says where.
#[cfg(target_os = "none")]
pub fn rehearse_download_mode(seconds: u32) -> Result<gpcv2247f::bootrom::Rehearsal, crate::rt::Stopped> {
    crate::rt::rehearse_download_mode(seconds)
}

/// Before the loader, which begins with an empty heap: nothing is freed, since the heap of before is no more.
#[cfg(target_os = "none")]
pub(crate) fn forget() {
    core::mem::forget(critical_section::with(|cs| DEVICE.borrow(cs).take()));
    composite::forget();
    print_too(false);
}

#[cfg(test)]
mod tests {
    use super::*;
    pub fn zeros(d: &[u32]) -> bool {
        d.iter().all(|w| *w == 0)
    }
    #[test]
    fn newest_text_stays() {
        let mut r = Ring::new(QUEUE);
        (0..QUEUE + 3).for_each(|i| r.push(i as u8));
        assert_eq!((r.room(), r.front()[0], r.front().len()), (0, 3, QUEUE - 3));
        r.skip(QUEUE - 3);
        assert_eq!(r.front(), [0, 1, 2]);
        r.skip(9);
        assert!(r.is_empty() && r.room() == QUEUE);
    }
}
