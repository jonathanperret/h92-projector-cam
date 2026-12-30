//! The USB socket: the camera as a serial port of the computer, or as any device that a class of the crate
//! [`usb_device`] makes.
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
//! **Loading the next app without touching the camera**: a computer that opens the serial port at 1200 bauds and closes
//! it starts the stock firmware's USB mode, see [`restart_to_loader`].
//!
//! The camera identifies itself as `1209:0001`, the pair that [pid.codes](https://pid.codes/1209/0001/) keeps for tests
//! of one's own: a device that is given to others needs its own.
use crate::Micros;
use alloc::boxed::Box;
use core::cell::RefCell;
use core::fmt::{self, Arguments, Write};
use critical_section::Mutex;
use gpcv2247f::interrupt::{self, Irq};
use gpcv2247f::time::Instant;
use gpcv2247f::{peripherals, usb as driver};
use usb_device::bus::UsbBusAllocator;
use usb_device::device::{StringDescriptors, UsbDevice, UsbDeviceBuilder, UsbDeviceState, UsbVidPid};
use usbd_serial::SerialPort;

mod disk;

pub use disk::{Blocks, DiskEnd};
pub use driver::{disconnect, Speed, Usb as Bus};
pub use usb_device;

/// For tests of one's own: <https://pid.codes/1209/0001/>
pub const TEST_ID: UsbVidPid = UsbVidPid(0x1209, 0x0001);

/// What waits for the computer: a few screens of text
const QUEUE: usize = 4096;
type Port = SerialPort<'static, Bus, [u8; 512], [u8; 128]>;

struct Device {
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

    /// The bus for the classes of [`usb_device`], once: `None` if it was taken before. The app must call
    /// `UsbDevice::poll` often, or from the interrupt `Irq::Usb`.
    pub fn bus(&mut self, speed: Speed) -> Option<UsbBusAllocator<Bus>> {
        Some(UsbBusAllocator::new(Bus::new(self.token.take()?, speed)))
    }

    /// Makes the camera a serial port (CDC-ACM), which needs no driver on the computer. It works in the interrupt from
    /// then on. Takes a quarter of a second the first time.
    ///
    /// # Panics
    /// If [`Usb::bus`] was called before.
    pub fn serial(&mut self) -> Serial {
        let running = critical_section::with(|cs| DEVICE.borrow(cs).borrow().is_some());
        if !running {
            let bus = self.bus(Speed::Full).expect("USB is in use");
            // For the rest of the program: there is one
            let bus: &'static UsbBusAllocator<Bus> = Box::leak(Box::new(bus));
            let port = SerialPort::new_with_store(bus, [0; 512], [0; 128]);
            let device = identity(bus).composite_with_iads().build();
            critical_section::with(|cs| {
                *DEVICE.borrow(cs).borrow_mut() = Some(Device {
                    device,
                    port,
                    out: Ring::new(),
                    open: false,
                    restart_at: None,
                });
            });
            interrupt::listen(Irq::Usb, serve);
        }
        Serial(())
    }
}

/// Who the camera says it is
fn identity(bus: &UsbBusAllocator<Bus>) -> UsbDeviceBuilder<'_, Bus> {
    let texts = StringDescriptors::default()
        .manufacturer("H92 SDK")
        .product("H92 projector camera")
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

fn serve() {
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
pub(crate) fn tick() {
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
    fn new() -> Ring {
        Ring {
            bytes: alloc::vec![0; QUEUE].into(),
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
    if critical_section::with(|cs| PRINT_TOO.borrow(cs).get()) {
        with(|d| {
            let _ = Text(&mut d.out).write_fmt(args);
            d.pump();
        });
    }
}

/// Leaves the app for the stock firmware's USB mode, where the computer can load the next app, with nobody at the
/// camera.
///
/// After a plain restart with a cable in, the stock firmware switches the camera off unless the power key is held. So
/// this copies it from the flash to the memory, as the BootROM does, and has it start as if the key were held. The flash
/// is only read. If the flash holds another program, the chip restarts.
///
/// The computer gets the disk if a card is in, however long the card takes to be ready; without a card, the webcam, which
/// takes no app. With the feature `mute`, the stock firmware leaves out the sounds of its menus and of its start.
pub fn restart_to_loader() -> ! {
    disconnect();
    #[cfg(target_os = "none")]
    {
        crate::sound::silence();
        crate::rt::start_stock_firmware();
    }
    crate::restart()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn newest_text_stays() {
        let mut r = Ring::new();
        (0..QUEUE + 3).for_each(|i| r.push(i as u8));
        assert_eq!((r.room(), r.front()[0], r.front().len()), (0, 3, QUEUE - 3));
        r.skip(QUEUE - 3);
        assert_eq!(r.front(), [0, 1, 2]);
        r.skip(9);
        assert!(r.is_empty() && r.room() == QUEUE);
    }
}
