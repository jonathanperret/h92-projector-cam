//! Pictures from the computer, straight into the memory of the screen's pictures: no processor touches a pixel.
//!
//! An interface of its own, beside the link: class `0xFF`, subclass `0x93`, protocol 1, with the bulk endpoint 2.
//! The computer first sends the vendor request 1 to the interface, without data (`bmRequestType` `0x41`), and again
//! whenever a picture did not go through whole. Each picture then is 153600 bytes, one after the other without anything
//! between: 240 x 320 pixels, RGB565 with the low byte first, turned as [`Frame`] has them.
use super::composite::{self, Descriptors, Function};
use super::{Bus, Speed};
use crate::screen::{Frame, Screen, PIXELS};
use crate::{lamp, Micros};
use alloc::boxed::Box;
use gpcv2247f::time::Instant;
use gpcv2247f::usb::{cancel_long, long_active, long_received, one_packet_at_a_time, receive_long};
use usb_device::bus::UsbBusAllocator;
use usb_device::class_prelude::*;
use usb_link::wire::is_for;

const CLASS: [u8; 3] = [0xFF, 0x93, 1];
const BEGIN: u8 = 1;
const LENGTH: usize = 2 * PIXELS;
/// Without a new picture on the screen for so long, the lamp goes off
const DARK_AFTER: Micros = Micros::from_secs(2);
/// And without one, or a request of the link, for so long, the app makes way for the loader
const LEAVE_AFTER: Micros = Micros::from_secs(60);

/// Pictures from the computer for the projector, made by [`Usb::pictures`](super::Usb::pictures).
///
/// The first one lights the lamp. It goes off when no new one has been shown for 2 seconds, whatever the reason: the
/// cable, the computer or the app. After 60 seconds without one, and without a request of the link, the app makes way for
/// the loader, also if it has panicked.
pub struct Pictures(pub(crate) ());

impl Pictures {
    /// Puts the newest picture in the place of the one that `screen` has in memory, for [`Screen::swap`]. False if none
    /// has come since the last one. Those between are left out.
    pub fn next(&mut self, screen: &mut Screen) -> bool {
        composite::with(|d| d.functions.pictures.next(screen.place())).unwrap_or(false)
    }
    /// Pictures are coming, and the lamp was lit for them.
    pub fn are_coming(&self) -> bool {
        composite::with(|d| d.functions.pictures.lit).unwrap_or(false)
    }
    /// How many have come whole
    pub fn received(&self) -> u32 {
        composite::with(|d| d.functions.pictures.received).unwrap_or(0)
    }
}

/// The function of the device. Without its endpoint it has no interface, and does nothing.
pub(crate) struct Inlet {
    interface: u8,
    endpoint: Option<Memory>,
    /// The computer has said that whole pictures follow
    begun: bool,
    /// `other` was not shown yet
    new: bool,
    received: u32,
    lit: bool,
    /// Or since the connection
    last_shown: Instant,
}
struct Memory {
    endpoint: EndpointOut<'static, Bus>,
    /// Where the controller writes
    coming: &'static mut Frame,
    other: &'static mut Frame,
}

impl Inlet {
    pub fn new(bus: Option<&'static UsbBusAllocator<Bus>>) -> Inlet {
        // The screen's own memory changes places with these, so they are never freed
        // SAFETY: all zeros is a valid array of numbers
        let frame = || Box::leak(unsafe { Box::<Frame>::new_zeroed().assume_init() });
        let with_memory = |bus: &'static UsbBusAllocator<Bus>| Memory {
            endpoint: bus
                .alloc(Some(2.into()), EndpointType::Bulk, 512, 0)
                .expect("the endpoint is free"),
            coming: frame(),
            other: frame(),
        };
        Inlet {
            interface: 0,
            endpoint: bus.map(with_memory),
            begun: false,
            new: false,
            received: 0,
            lit: false,
            last_shown: Instant::now(),
        }
    }
    fn next(&mut self, place: &mut &'static mut Frame) -> bool {
        let Some(m) = self.endpoint.as_mut().filter(|_| self.new) else {
            return false;
        };
        core::mem::swap(place, &mut m.other);
        self.new = false;
        self.last_shown = Instant::now();
        // Not each time: Power with the projector's key may have switched it off
        if !core::mem::replace(&mut self.lit, true) {
            lamp::set(true);
        }
        true
    }
    /// Nothing for so long that the app must end. `link`: since its last request
    pub fn is_over(&self, link: Micros) -> bool {
        self.endpoint.is_some() && link.min(self.last_shown.elapsed()) >= LEAVE_AFTER
    }
    pub fn lamp_off(&mut self) {
        if core::mem::take(&mut self.lit) {
            lamp::set(false);
        }
    }
    /// Lets the next picture in, if none is on its way. What fails is tried again by `work`.
    fn listen(&mut self) {
        if let Some(m) = self.endpoint.as_mut().filter(|_| self.begun && !long_active()) {
            // SAFETY: nobody else has `coming`, and it is never freed
            let _ = unsafe { receive_long(m.coming.0.as_mut_ptr().cast(), LENGTH) };
        }
    }
}

impl UsbClass<Bus> for Inlet {
    fn reset(&mut self) {
        self.begun = false;
    }
    fn control_out(&mut self, x: ControlOut<Bus>) {
        let r = *x.request();
        if self.endpoint.is_none() || !is_for(&r, self.interface) {
            return;
        }
        if r.request != BEGIN {
            let _ = x.reject();
            return;
        }
        // Part of a picture may have come
        cancel_long();
        one_packet_at_a_time(true);
        self.begun = true;
        self.listen();
        let _ = x.accept();
    }
    fn endpoint_out(&mut self, _: EndpointAddress) {
        let Some(m) = &mut self.endpoint else { return };
        if long_received().is_some() {
            core::mem::swap(&mut m.coming, &mut m.other);
            self.new = true;
            self.received += 1;
        } else {
            // A packet from before the request: it would keep the queue
            let _ = m.endpoint.read(&mut [0; 512]);
        }
        self.listen();
    }
}
impl Function for Inlet {
    fn interfaces(&self) -> u8 {
        self.endpoint.is_some() as u8
    }
    fn place(&mut self, first: u8) {
        self.interface = first;
    }
    fn describe(&self, d: &mut Descriptors) {
        if let Some(m) = &self.endpoint {
            let largest = if d.speed() == Speed::High { 512 } else { 64 };
            d.interface(self.interface, 0, CLASS);
            d.endpoint(&m.endpoint, largest, 0, &[]);
        }
    }
    fn work(&mut self, _: &Bus) {
        self.listen();
        if self.last_shown.elapsed() >= DARK_AFTER {
            self.lamp_off();
        }
    }
}
