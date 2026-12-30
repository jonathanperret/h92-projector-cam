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
use gpcv2247f::regs::usb::*;
use gpcv2247f::time::Instant;
use gpcv2247f::usb::{
    cancel_long, long_active, long_left, long_received, one_packet_at_a_time, receive_long, LONG_UNIT,
};
use usb_device::bus::UsbBusAllocator;
use usb_device::class_prelude::*;
use usb_link::wire::is_for;

const CLASS: [u8; 3] = [0xFF, 0x93, 1];
const BEGIN: u8 = 1;
const LENGTH: usize = 2 * PIXELS;
/// To the computer: [`State`]
const TELL: u8 = 2;
/// Bytes in one DMA. The camera was seen to take 65536 at once, and not a whole picture
const PIECE: usize = LENGTH / 3;
/// Without a new picture on the screen for so long, the lamp goes off
const DARK_AFTER: Micros = Micros::from_secs(2);
/// And without one, or a request of the link, for so long, the app ends
const LEAVE_AFTER: Micros = Micros::from_secs(60);

/// Pictures from the computer for the projector, made by [`Usb::pictures`](super::Usb::pictures).
///
/// The first one lights the lamp. It goes off when no new one has been shown for 2 seconds, whatever the reason: the
/// cable, the computer or the app. After 60 seconds without one, and without a request of the link, the app ends by
/// [`leave_for_home`](super::leave_for_home), also if it has panicked. So it does when the computer asks for the loader.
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
    pub fn state(&self) -> State {
        composite::with(|d| d.functions.pictures.state()).unwrap_or_default()
    }
    /// How many have come whole
    pub fn received(&self) -> u32 {
        composite::with(|d| d.functions.pictures.received).unwrap_or(0)
    }
}

/// For trials: how the reception stands. In this order: requests to begin; transfers given up; what the DMA had left at the
/// last of these; bytes in one DMA; bytes of the picture that is coming, without the DMA that runs; whole pictures; then the
/// registers rUDC_EP12DMA, rEP12_CTRL, rUDC_IRQ_FLAG, rUDC_IRQ_ENABLE, rDLCIF_UDLC and rDLCIE_UDLC.
pub type State = [u32; 12];

/// Before another program takes the memory: no DMA writes to it any more, and the lamp is off.
#[cfg(target_os = "none")]
pub(super) fn stop() {
    lamp::set(false);
    super::disconnect();
}

/// The function of the device. Without its endpoint it has no interface, and does nothing.
pub(crate) struct Inlet {
    interface: u8,
    endpoint: Option<Memory>,
    /// The computer has said that whole pictures follow
    begun: bool,
    /// Bytes in one DMA
    piece: usize,
    /// Of the picture that is coming
    filled: usize,
    begins: u32,
    cancels: u32,
    /// At the last cancel
    left: usize,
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
            piece: PIECE,
            filled: 0,
            begins: 0,
            cancels: 0,
            left: 0,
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
    /// The app has pictures, and ends in its home rather than in the loader.
    pub fn is_there(&self) -> bool {
        self.endpoint.is_some()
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
            let _ = unsafe { receive_long(m.coming.0.as_mut_ptr().cast::<u8>().add(self.filled), self.piece) };
        }
    }
    /// Whole pictures follow, in pieces of so many bytes.
    fn begin(&mut self, piece: usize) -> bool {
        if !(1..=LENGTH).contains(&piece) || !LENGTH.is_multiple_of(piece) {
            return false;
        }
        self.begins += 1;
        // If nothing has come since the last time, all is ready
        let ready = self.begun && self.filled == 0 && piece == self.piece && long_active() && long_left() == piece;
        if !ready {
            if long_active() {
                self.cancels += 1;
                self.left = long_left();
                cancel_long();
            }
            one_packet_at_a_time(true);
            (self.begun, self.piece, self.filled) = (true, piece, 0);
            self.listen();
        }
        true
    }
    fn state(&self) -> State {
        let now = [
            RUDC_EP12DMA,
            REP12_CTRL,
            RUDC_IRQ_FLAG,
            RUDC_IRQ_ENABLE,
            RDLCIF_UDLC,
            RDLCIE_UDLC,
        ]
        .map(|r| r.read());
        let [a, b, c, d, e, f] = now;
        let (left, piece, filled) = (self.left as u32, self.piece as u32, self.filled as u32);
        [
            self.begins,
            self.cancels,
            left,
            piece,
            filled,
            self.received,
            a,
            b,
            c,
            d,
            e,
            f,
        ]
    }
}

impl UsbClass<Bus> for Inlet {
    fn reset(&mut self) {
        (self.begun, self.filled) = (false, 0);
    }
    fn control_in(&mut self, x: ControlIn<Bus>) {
        let r = *x.request();
        if self.endpoint.is_none() || !is_for(&r, self.interface) {
            return;
        }
        let _ = if r.request == TELL {
            let mut answer = [0; size_of::<State>()];
            let (words, _) = answer.as_chunks_mut();
            words
                .iter_mut()
                .zip(self.state())
                .for_each(|(to, w)| *to = w.to_le_bytes());
            x.accept_with(&answer)
        } else {
            x.reject()
        };
    }
    fn control_out(&mut self, x: ControlOut<Bus>) {
        let r = *x.request();
        if self.endpoint.is_none() || !is_for(&r, self.interface) {
            return;
        }
        // The value, for trials: units of 512 bytes in one DMA; 0 for ours
        let piece = if r.value == 0 {
            PIECE
        } else {
            LONG_UNIT * r.value as usize
        };
        let good = r.request == BEGIN && self.begin(piece);
        let _ = if good { x.accept() } else { x.reject() };
    }
    fn endpoint_out(&mut self, _: EndpointAddress) {
        let Some(m) = &mut self.endpoint else { return };
        if let Some(n) = long_received() {
            self.filled += n;
            if self.filled == LENGTH {
                core::mem::swap(&mut m.coming, &mut m.other);
                (self.new, self.filled) = (true, 0);
                self.received += 1;
            }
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
