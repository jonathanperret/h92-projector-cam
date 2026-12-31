//! The camera as one USB device with several functions, all there at the same time.
//!
//! **To add a function**: a type with [`Function`], and with [`Extra`] if only some apps have it, which is then the first in
//! the order of the interfaces. Its endpoints come from the bus, when it is made; what the hardware
//! has is in [`gpcv2247f::usb`] and `soc/usb.md`. The number of the video's second interface must stay 1, and that of the
//! sound's second one 3: the controller looks at the settings of these.
//!
//! What only some apps need must not be linked into the others: so those hand a function that makes it to [`start`], as
//! [`super::Usb::pictures`] does, and nothing here names its type.
//!
//! All of it runs in the USB interrupt, so nothing here may wait. What takes longer belongs in the app's own time.
use super::link::{Link, Then};
use super::{identity, interrupt, Bus, Irq, Speed};
use crate::Micros;
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::any::Any;
use core::cell::RefCell;
use critical_section::Mutex;
use usb_device::bus::UsbBusAllocator;
use usb_device::class_prelude::*;
use usb_device::control::{Recipient, RequestType};
use usb_device::device::{UsbDevice, UsbDeviceState};
use usb_device::endpoint::{Endpoint, EndpointDirection};
use usb_link::wire::Leave;

/// One or more interfaces that belong together: a webcam, a disk. The requests of [`UsbClass`] reach every function, so
/// each must look at the interface that they are for. `get_configuration_descriptors` is not used.
pub(crate) trait Function: UsbClass<Bus> {
    fn interfaces(&self) -> u8;
    /// The number of its first interface, once, before anything else.
    fn place(&mut self, first: u8);
    /// Its interfaces and endpoints.
    fn describe(&self, d: &mut Descriptors);
    /// The computer has chosen a setting of one of its interfaces; also 0 after each configuration.
    fn setting(&mut self, _: &Bus, _interface: u8, _setting: u8) {}
    /// After each interrupt of the controller, and every 10 ms.
    fn work(&mut self, _: &Bus) {}
}

/// A function of the apps that ask for it. Such an app ends in its home rather than in the loader.
pub(crate) trait Extra: Function + Send {
    /// Every 10 ms. Whether the app must end; `ends`: it does in any case. `link`: the time since its last request
    fn is_over(&mut self, link: Micros, ends: bool) -> bool;
    /// After each interrupt of the controller, and every 10 ms. In here, so that only the apps with such a function have the
    /// code
    fn after(&mut self, bus: &Bus, configured: bool, seen: &mut Seen) {
        let settings = if configured { gpcv2247f::usb::settings() } else { 0 };
        let anew = configured && !seen.configured;
        let before = core::mem::replace(seen, Seen { configured, settings }).settings;
        for i in 0..self.interfaces() {
            let of = |s: u32| (s >> (4 * i) & 0xF) as u8;
            if anew || of(settings) != of(before) {
                self.setting(bus, i, of(settings));
            }
        }
        self.work(bus);
    }
    /// For who knows its type
    fn any(&mut self) -> &mut dyn Any;
}
pub(crate) type MakeExtra = fn(&'static UsbBusAllocator<Bus>) -> Box<dyn Extra>;

pub(crate) struct Functions {
    pub link: Link,
    pub extra: Option<Box<dyn Extra>>,
}
impl Functions {
    fn new(bus: &'static UsbBusAllocator<Bus>, extra: Option<MakeExtra>) -> Functions {
        Functions {
            link: Link::new(),
            extra: extra.map(|make| make(bus)),
        }
    }
}

/// Writes the descriptors of a configuration.
pub(crate) struct Descriptors {
    bytes: Vec<u8>,
    speed: Speed,
    /// Where the number of endpoints of the last interface is
    endpoints: usize,
}
impl Descriptors {
    fn new(speed: Speed) -> Descriptors {
        // Its length and the number of interfaces come later. Configuration 1, own power, 100 mA
        let bytes = [9, 2, 0, 0, 0, 1, 0, 0xC0, 50].into();
        Descriptors {
            bytes,
            speed,
            endpoints: 0,
        }
    }
    /// The speed of the bus that they are for
    pub fn speed(&self) -> Speed {
        self.speed
    }
    /// A descriptor of any type, without its length and type.
    pub fn write(&mut self, kind: u8, body: &[u8]) {
        self.bytes.extend([body.len() as u8 + 2, kind]);
        self.bytes.extend(body);
    }
    /// The next `count` interfaces are one function: needed for more than one.
    #[allow(dead_code)] // for the functions to come
    pub fn association(&mut self, first: u8, count: u8, [class, subclass, protocol]: [u8; 3]) {
        self.write(11, &[first, count, class, subclass, protocol, 0]);
    }
    pub fn interface(&mut self, number: u8, setting: u8, [class, subclass, protocol]: [u8; 3]) {
        const INTERFACES: usize = 4;
        self.bytes[INTERFACES] += (setting == 0) as u8;
        self.endpoints = self.bytes.len() + 4;
        self.write(4, &[number, setting, 0, class, subclass, protocol, 0]);
    }
    /// `largest` packet and `interval` for the speed of this bus. `more`: what the class adds
    pub fn endpoint<D: EndpointDirection>(&mut self, e: &Endpoint<Bus, D>, largest: u16, interval: u8, more: &[u8]) {
        self.bytes[self.endpoints] += 1;
        let [low, high] = largest.to_le_bytes();
        let body = [e.address().into(), e.ep_type().to_bm_attributes(), low, high, interval];
        self.write(5, &[&body, more].concat());
    }
    fn finish(mut self) -> Vec<u8> {
        let length = (self.bytes.len() as u16).to_le_bytes();
        self.bytes[2..4].copy_from_slice(&length);
        self.bytes
    }
}

/// Keeps an answer until it has gone. Those of `usb_device` hold 128 bytes, and longer ones must stay where they are.
#[derive(Default)]
pub(crate) struct Kept(Vec<u8>);
impl Kept {
    pub fn answer(&mut self, x: ControlIn<Bus>, d: Vec<u8>) {
        // Only long ones, so that `usb_device` never goes on with a short one left from a transfer that was given up
        if d.len() <= 128 {
            let _ = x.accept_with(&d);
            return;
        }
        self.0 = d;
        // SAFETY: the next answer is asked for when this one has gone, or was given up; the device goes before `self`
        let d: &'static [u8] = unsafe { core::slice::from_raw_parts(self.0.as_ptr(), self.0.len()) };
        let _ = x.accept_with_static(d);
    }
}

/// Answers for the descriptors, first of all classes: `usb_device` has no room for ours, and one speed only.
pub(super) struct Layout {
    full: Vec<u8>,
    high: Vec<u8>,
    /// The device can do both
    both: bool,
    /// The device's class, subclass and protocol
    class: [u8; 3],
    kept: Kept,
}
impl UsbClass<Bus> for Layout {
    fn control_in(&mut self, x: ControlIn<Bus>) {
        let r = *x.request();
        const GET_DESCRIPTOR: u8 = 6;
        if (r.request_type, r.recipient, r.request) != (RequestType::Standard, Recipient::Device, GET_DESCRIPTOR) {
            return;
        }
        let now = gpcv2247f::usb::speed();
        match r.value >> 8 {
            CONFIGURATION => {
                let d = self.of(now);
                self.kept.answer(x, d);
            }
            // What it would be at the other speed: the device, and its configuration
            QUALIFIER if self.both => {
                let [class, subclass, protocol] = self.class;
                // USB 2.1, as `usb_device` says in the device's descriptor
                self.kept
                    .answer(x, [10, 6, 0x10, 2, class, subclass, protocol, 64, 1, 0].into());
            }
            OTHER_SPEED if self.both => {
                let mut d = self.of(if now == Speed::High { Speed::Full } else { Speed::High });
                d[1] = OTHER_SPEED as u8;
                self.kept.answer(x, d);
            }
            _ => {}
        }
    }
}
const CONFIGURATION: u16 = 2;
const QUALIFIER: u16 = 6;
const OTHER_SPEED: u16 = 7;
impl Layout {
    /// `describe` writes the interfaces and endpoints for a speed.
    pub fn new(speed: Speed, class: [u8; 3], mut describe: impl FnMut(&mut Descriptors)) -> Layout {
        let mut of = |speed| {
            let mut d = Descriptors::new(speed);
            describe(&mut d);
            d.finish()
        };
        Layout {
            full: of(Speed::Full),
            high: of(Speed::High),
            both: speed == Speed::High,
            class,
            kept: Kept::default(),
        }
    }
    fn of_functions(functions: &mut Functions, speed: Speed) -> Layout {
        let Functions { link, extra } = functions;
        if let Some(extra) = extra {
            extra.place(0);
        }
        link.place(extra.as_ref().map_or(0, |e| e.interfaces()));
        Layout::new(speed, [0xEF, 2, 1], |d| {
            if let Some(extra) = &*extra {
                extra.describe(d);
            }
            link.describe(d);
        })
    }
    fn of(&self, speed: Speed) -> Vec<u8> {
        match speed {
            Speed::Full => self.full.clone(),
            Speed::High => self.high.clone(),
        }
    }
}

pub(crate) struct Composite {
    /// The address of `device`'s bus, on the heap: freed after all that use it
    bus: usize,
    device: UsbDevice<'static, Bus>,
    layout: Layout,
    pub functions: Functions,
    seen: Seen,
}
/// As at the last look, for the extra function
#[derive(Default)]
pub(crate) struct Seen {
    configured: bool,
    /// 4 bits for each interface
    settings: u32,
}
static DEVICE: Mutex<RefCell<Option<Composite>>> = Mutex::new(RefCell::new(None));

/// Calls `f` with the device, unless there is none or it is at work: a message from a fault in the middle.
pub(crate) fn with<T>(f: impl FnOnce(&mut Composite) -> T) -> Option<T> {
    critical_section::with(|cs| Some(f(DEVICE.borrow(cs).try_borrow_mut().ok()?.as_mut()?)))
}

/// A panic has come while the device was at work: it serves the computer no more, nor does [`tick`] end the app.
#[cfg(target_os = "none")]
pub(crate) fn is_stuck() -> bool {
    critical_section::with(|cs| DEVICE.borrow(cs).try_borrow_mut().is_err())
}

/// Connects the device; it works in the interrupt from then on. `extra` makes one more function
pub(crate) fn start(bus: UsbBusAllocator<Bus>, speed: Speed, extra: Option<MakeExtra>) {
    let bus = Box::into_raw(Box::new(bus));
    let address = bus as usize;
    // SAFETY: it lives until `stop`, which drops all that uses it first
    let bus: &'static UsbBusAllocator<Bus> = unsafe { &*bus };
    let mut functions = Functions::new(bus, extra);
    let layout = Layout::of_functions(&mut functions, speed);
    let device = identity(bus, "H92 projector camera").composite_with_iads().build();
    critical_section::with(|cs| {
        *DEVICE.borrow(cs).borrow_mut() = Some(Composite {
            bus: address,
            device,
            layout,
            functions,
            seen: Seen::default(),
        });
    });
    interrupt::listen(Irq::Usb, serve);
}
/// Leaves the bus. Whether there was a device.
pub(crate) fn stop() -> bool {
    let Some(old) = critical_section::with(|cs| DEVICE.borrow(cs).borrow_mut().take()) else {
        return false;
    };
    interrupt::ignore(Irq::Usb);
    super::disconnect();
    let bus = old.bus;
    drop(old);
    // SAFETY: made by `Box::into_raw` in `start`; what borrowed it is gone
    drop(unsafe { Box::from_raw(bus as *mut UsbBusAllocator<Bus>) });
    true
}
/// Before a program that begins with an empty heap: nothing is freed.
#[cfg_attr(not(target_os = "none"), allow(dead_code))]
pub(crate) fn forget() {
    core::mem::forget(critical_section::with(|cs| DEVICE.borrow(cs).take()));
}

pub(crate) fn serve() {
    with(Composite::serve);
}

impl Composite {
    pub fn configured(&self) -> bool {
        self.device.state() == UsbDeviceState::Configured
    }
    fn serve(&mut self) {
        loop {
            // No heap here: this also runs after a panic
            let Functions { link, extra } = &mut self.functions;
            let more = match extra {
                Some(extra) => self.device.poll(&mut [&mut self.layout, link, &mut **extra]),
                None => self.device.poll(&mut [&mut self.layout, link]),
            };
            if !more {
                break;
            }
        }
        let configured = self.configured();
        // The link has no settings, and nothing to do here
        if let Some(extra) = &mut self.functions.extra {
            extra.after(self.device.bus(), configured, &mut self.seen);
        }
    }
}

/// Every 10 ms, in the interrupt.
#[cfg_attr(not(target_os = "none"), allow(dead_code))] // called by the runtime
pub(crate) fn tick() {
    // Outside of `with`: these do not come back
    match with(|d| {
        d.serve();
        let Functions { link, extra } = &mut d.functions;
        let mut then = link.then();
        if let Some(extra) = extra {
            if extra.is_over(link.quiet(), then.is_some()) && then.is_none() {
                then = Some(Then::Leave(Leave::Loader));
            }
        }
        then.map(|t| (t, extra.is_some()))
    })
    .flatten()
    {
        Some((Then::Leave(Leave::Loader), true)) => super::leave_for_home(),
        Some((Then::Leave(Leave::Loader), _)) => super::leave_as_asked(),
        Some((Then::Leave(Leave::DownloadMode), _)) => super::restart_to_download_mode(),
        #[cfg(target_os = "none")]
        Some((Then::Start(program), _)) => {
            super::disconnect();
            crate::exec::start(program, 0)
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_configuration() {
        let mut d = Descriptors::new(Speed::Full);
        d.association(0, 2, [14, 3, 0]);
        d.interface(0, 0, [14, 1, 0]);
        d.interface(1, 0, [14, 2, 0]);
        d.interface(1, 1, [14, 2, 0]);
        let d = d.finish();
        assert_eq!(d[..9], [9, 2, 44, 0, 2, 1, 0, 0xC0, 50]);
        assert_eq!(d[9..17], [8, 11, 0, 2, 14, 3, 0, 0]);
        assert_eq!(d[35..], [9, 4, 1, 1, 0, 14, 2, 0, 0]);
    }
}
