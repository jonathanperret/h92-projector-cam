//! Pictures from the computer, straight into the memory of the screen's pictures: no processor touches a pixel.
//!
//! An interface of its own, beside the link: class `0xFF`, subclass `0x93`, protocol 1, with the bulk endpoint 2.
//! The computer first sends the vendor request 1 to the interface, without data (`bmRequestType` `0x41`), and again
//! whenever a picture did not go through whole. Each picture then is 153600 bytes, one after the other without anything
//! between: 240 x 320 pixels, RGB565 with the low byte first, turned as [`Frame`] has them.
//!
//! Sound comes beside them, by the vendor request 3 to the interface: up to 4096 bytes of samples, at their own pace.
use super::composite::{self, Descriptors, Function};
use super::sound::Speaker;
use super::{Bus, Speed};
use crate::screen::{Frame, Screen, PIXELS};
use crate::{lamp, Micros};
use alloc::boxed::Box;
use alloc::vec::Vec;
use gpcv2247f::regs::usb::*;
use gpcv2247f::time::Instant;
use gpcv2247f::usb::{
    cancel_long, large_data, long_active, long_left, long_received, one_packet_at_a_time, receive_long, trial_good,
    trial_state, trial_way, LONG_UNIT,
};
use usb_device::bus::UsbBusAllocator;
use usb_device::class_prelude::*;
use usb_link::wire::is_for;

const CLASS: [u8; 3] = [0xFF, 0x93, 1];
const BEGIN: u8 = 1;
const LENGTH: usize = 2 * PIXELS;
/// To the computer: [`State`]
const TELL: u8 = 2;
/// From the computer: samples, 48000 a second, signed, 16 bits, low byte first, one channel
const SOUND: u8 = 3;
/// For `tools/usb_check.py`. Keeps the data of the request; to the computer: gives them back, or with a value below 0x100
/// those from that packet of 64 bytes on
const ECHO: u8 = 4;
/// TRIAL: another way to receive on endpoint 0, by the low byte of the value; with the high one the processor is busy
/// after each answer of the next 500 ms. To the computer: the way, and counts
const WAY: u8 = 5;
/// Bytes in one DMA. The camera was seen to take 65536 at once, and not a whole picture
const PIECE: usize = LENGTH / 3;
/// Without a new picture on the screen for so long, the lamp goes off
const DARK_AFTER: Micros = Micros::from_secs(2);
/// In ms. Without a picture shown, or a request of the link, for so long, the app ends. A test writes a shorter one here, by this
/// name in the ELF file's table of symbols.
#[cfg_attr(target_os = "none", no_mangle)]
static H92_LEAVE_AFTER: u32 = 60_000;
fn leave_after() -> Micros {
    // SAFETY: a static. Volatile, as the compiler does not know that it is changed
    Micros::from_millis(unsafe { core::ptr::addr_of!(H92_LEAVE_AFTER).read_volatile() }.into())
}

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
    /// Plays the sound that comes with them from now on. The output then has 48000 samples a second.
    pub fn play_on(&mut self, sound: &mut crate::sound::Sound) {
        let speaker = Speaker::new(sound);
        composite::with(|d| d.functions.pictures.speaker = Some(speaker));
    }
    /// Pictures are coming, and the lamp was lit for them.
    pub fn are_coming(&self) -> bool {
        composite::with(|d| d.functions.pictures.is_lit()).unwrap_or(false)
    }
    pub fn state(&self) -> State {
        composite::with(|d| d.functions.pictures.state()).unwrap_or_default()
    }
    /// How many have come whole
    pub fn received(&self) -> u32 {
        composite::with(|d| d.functions.pictures.received()).unwrap_or(0)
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

/// What has come, and what follows from that: all but the controller, the lamp and the clock. `T` is the place of a picture.
struct Flow<T> {
    /// Where the controller writes
    coming: T,
    other: T,
    /// The computer has said that whole pictures follow
    begun: bool,
    /// Bytes in one DMA
    piece: usize,
    /// Of the picture that is coming
    filled: usize,
    /// `other` was not shown yet
    new: bool,
    received: u32,
    lit: bool,
}
#[derive(Debug, PartialEq)]
enum Begin {
    Refused,
    /// Nothing has come since the last time: the DMA that runs is the right one
    Ready,
    Anew,
}
impl<T> Flow<T> {
    fn new(coming: T, other: T) -> Flow<T> {
        Flow {
            coming,
            other,
            begun: false,
            piece: PIECE,
            filled: 0,
            new: false,
            received: 0,
            lit: false,
        }
    }
    /// Whole pictures follow, in pieces of so many bytes. `left`: what the DMA has still to move, if one runs
    fn begin(&mut self, piece: usize, left: Option<usize>) -> Begin {
        if !(1..=LENGTH).contains(&piece) || !LENGTH.is_multiple_of(piece) {
            return Begin::Refused;
        }
        if self.begun && self.filled == 0 && piece == self.piece && left == Some(piece) {
            return Begin::Ready;
        }
        (self.begun, self.piece, self.filled) = (true, piece, 0);
        Begin::Anew
    }
    /// A DMA has ended.
    fn came(&mut self, bytes: usize) {
        self.filled += bytes;
        if self.filled == LENGTH {
            core::mem::swap(&mut self.coming, &mut self.other);
            (self.new, self.filled) = (true, 0);
            self.received += 1;
        }
    }
    /// The newest picture for `place`, if it was not shown
    fn next(&mut self, place: &mut T) -> bool {
        if self.new {
            core::mem::swap(place, &mut self.other);
        }
        core::mem::take(&mut self.new)
    }
}
/// `shown`: how long ago a picture was shown the last time; `link`: since its last request
fn is_over(shown: Micros, link: Micros) -> bool {
    link.min(shown) >= leave_after()
}
fn is_dark(shown: Micros) -> bool {
    shown >= DARK_AFTER
}

/// The function of the device. Without its endpoint it has no interface, and does nothing.
pub(crate) struct Inlet {
    interface: u8,
    parts: Option<(EndpointOut<'static, Bus>, Flow<&'static mut Frame>)>,
    speaker: Option<Speaker>,
    echo: Vec<u8>,
    begins: u32,
    cancels: u32,
    /// At the last cancel
    left: usize,
    /// Or since the connection
    last_shown: Instant,
}

impl Inlet {
    pub fn new(bus: Option<&'static UsbBusAllocator<Bus>>) -> Inlet {
        // The screen's own memory changes places with these, so they are never freed
        // SAFETY: all zeros is a valid array of numbers
        let frame = || Box::leak(unsafe { Box::<Frame>::new_zeroed().assume_init() });
        let parts = |bus: &'static UsbBusAllocator<Bus>| {
            let endpoint = bus.alloc(Some(2.into()), EndpointType::Bulk, 512, 0);
            (endpoint.expect("the endpoint is free"), Flow::new(frame(), frame()))
        };
        Inlet {
            interface: 0,
            parts: bus.map(parts),
            speaker: None,
            echo: Vec::new(),
            begins: 0,
            cancels: 0,
            left: 0,
            last_shown: Instant::now(),
        }
    }
    fn next(&mut self, place: &mut &'static mut Frame) -> bool {
        let Some((_, flow)) = &mut self.parts else {
            return false;
        };
        if !flow.next(place) {
            return false;
        }
        self.last_shown = Instant::now();
        // Not each time: Power with the projector's key may have switched it off
        if !core::mem::replace(&mut flow.lit, true) {
            lamp::set(true);
        }
        true
    }
    fn is_lit(&self) -> bool {
        self.parts.as_ref().is_some_and(|(_, f)| f.lit)
    }
    fn received(&self) -> u32 {
        self.parts.as_ref().map_or(0, |(_, f)| f.received)
    }
    /// Nothing for so long that the app must end. `link`: since its last request
    pub fn is_over(&self, link: Micros) -> bool {
        self.is_there() && is_over(self.last_shown.elapsed(), link)
    }
    /// The app has pictures, and ends in its home rather than in the loader.
    pub fn is_there(&self) -> bool {
        self.parts.is_some()
    }
    pub fn lamp_off(&mut self) {
        if let Some((_, flow)) = &mut self.parts {
            if core::mem::take(&mut flow.lit) {
                lamp::set(false);
            }
        }
    }
    /// Lets the next picture in, if none is on its way. What fails is tried again by `work`.
    fn listen(&mut self) {
        if let Some((_, f)) = self.parts.as_mut().filter(|(_, f)| f.begun && !long_active()) {
            // SAFETY: nobody else has `coming`, and it is never freed
            let _ = unsafe { receive_long(f.coming.0.as_mut_ptr().cast::<u8>().add(f.filled), f.piece) };
        }
    }
    fn begin(&mut self, piece: usize) -> bool {
        let Some((_, flow)) = &mut self.parts else { return false };
        let left = long_active().then(long_left);
        let begin = flow.begin(piece, left);
        if begin == Begin::Refused {
            return false;
        }
        self.begins += 1;
        if begin == Begin::Anew {
            if let Some(left) = left {
                self.cancels += 1;
                self.left = left;
                cancel_long();
            }
            one_packet_at_a_time(true);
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
        let (piece, filled) = self.parts.as_ref().map_or((0, 0), |(_, f)| (f.piece, f.filled));
        [
            self.begins,
            self.cancels,
            self.left as u32,
            piece as u32,
            filled as u32,
            self.received(),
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
        if let Some((_, flow)) = &mut self.parts {
            (flow.begun, flow.filled) = (false, 0);
        }
    }
    fn control_in(&mut self, x: ControlIn<Bus>) {
        let r = *x.request();
        if !self.is_there() || !is_for(&r, self.interface) {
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
        } else if r.request == WAY {
            trial_good();
            x.accept_with(&trial_state().map(u32::to_le_bytes).concat())
        } else if r.request == ECHO {
            trial_good();
            let from = if r.value < 0x100 { 64 * r.value as usize } else { 0 };
            let from = from.min(self.echo.len());
            // SAFETY: what is sent is not changed before the next request
            let d = unsafe { core::slice::from_raw_parts(self.echo.as_ptr().add(from), self.echo.len() - from) };
            x.accept_with_static(d)
        } else {
            x.reject()
        };
    }
    fn control_out(&mut self, x: ControlOut<Bus>) {
        let r = *x.request();
        if !self.is_there() || !is_for(&r, self.interface) {
            return;
        }
        // The value, for trials: units of 512 bytes in one DMA; 0 for ours
        let piece = if r.value == 0 {
            PIECE
        } else {
            LONG_UNIT * r.value as usize
        };
        let with_data = |f: &mut dyn FnMut(&[u8])| {
            if r.length > 0 {
                f(x.data())
            } else {
                large_data(f)
            }
            true
        };
        let good = match (r.request, &mut self.speaker) {
            (BEGIN, _) => self.begin(piece),
            (SOUND, Some(s)) => with_data(&mut |d| s.play(d)),
            (WAY, _) => {
                trial_way(r.value as usize & 0xFF, r.value >> 8 != 0);
                true
            }
            (ECHO, _) => with_data(&mut |d| {
                trial_good();
                self.echo.clear();
                self.echo.extend(d);
            }),
            _ => false,
        };
        let _ = if good { x.accept() } else { x.reject() };
    }
    fn endpoint_out(&mut self, _: EndpointAddress) {
        let Some((endpoint, flow)) = &mut self.parts else {
            return;
        };
        if let Some(n) = long_received() {
            flow.came(n);
        } else {
            // A packet from before the request: it would keep the queue
            let _ = endpoint.read(&mut [0; 512]);
        }
        self.listen();
    }
}
impl Function for Inlet {
    fn interfaces(&self) -> u8 {
        self.is_there() as u8
    }
    fn place(&mut self, first: u8) {
        self.interface = first;
    }
    fn describe(&self, d: &mut Descriptors) {
        if let Some((endpoint, _)) = &self.parts {
            let largest = if d.speed() == Speed::High { 512 } else { 64 };
            d.interface(self.interface, 0, CLASS);
            d.endpoint(endpoint, largest, 0, &[]);
        }
    }
    fn work(&mut self, _: &Bus) {
        self.listen();
        if is_dark(self.last_shown.elapsed()) {
            self.lamp_off();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The places hold a number instead of a picture.
    fn flow() -> Flow<u8> {
        let mut f = Flow::new(0, 0);
        assert_eq!(f.begin(PIECE, None), Begin::Anew);
        f
    }
    fn whole(f: &mut Flow<u8>, picture: u8) {
        f.coming = picture;
        (0..LENGTH / f.piece).for_each(|_| f.came(f.piece));
    }
    fn shown(f: &mut Flow<u8>) -> Option<u8> {
        let mut place = 0;
        f.next(&mut place).then_some(place)
    }
    #[test]
    fn three_pieces_make_a_picture() {
        let mut f = flow();
        f.coming = 1;
        for filled in [PIECE, 2 * PIECE] {
            f.came(PIECE);
            assert_eq!((f.filled, shown(&mut f)), (filled, None));
        }
        f.came(PIECE);
        assert_eq!((f.filled, f.received), (0, 1));
        assert_eq!((shown(&mut f), shown(&mut f)), (Some(1), None));
    }
    #[test]
    fn the_newest_is_kept() {
        let mut f = flow();
        (1..=3).for_each(|i| whole(&mut f, i));
        // Part of another does not touch it
        f.came(PIECE);
        assert_eq!((shown(&mut f), shown(&mut f), f.received), (Some(3), None, 3));
    }
    #[test]
    fn begun_again_after_a_part() {
        let mut f = flow();
        // Within the first piece, after it, and with nothing come
        assert_eq!(f.begin(PIECE, Some(PIECE - 512)), Begin::Anew);
        f.came(PIECE);
        assert_eq!(f.begin(PIECE, Some(PIECE)), Begin::Anew);
        assert_eq!(f.filled, 0);
        assert_eq!(f.begin(PIECE, Some(PIECE)), Begin::Ready);
        whole(&mut f, 5);
        assert_eq!(shown(&mut f), Some(5));
    }
    #[test]
    fn lengths_of_a_piece() {
        let mut f = flow();
        for wrong in [0, 7 * 512, 2 * LENGTH] {
            assert_eq!(f.begin(wrong, None), Begin::Refused);
        }
        assert_eq!(f.piece, PIECE);
        for good in [512, LENGTH] {
            assert_eq!(f.begin(good, Some(PIECE)), Begin::Anew);
            whole(&mut f, 1);
            assert_eq!(shown(&mut f), Some(1));
        }
    }
    #[test]
    fn limits() {
        let ms = Micros::from_millis;
        assert!(!is_dark(ms(1999)) && is_dark(ms(2000)));
        // 60 s, of both
        assert!(is_over(ms(60_000), ms(60_000)));
        assert!(!is_over(ms(59_999), ms(90_000)) && !is_over(ms(90_000), ms(59_999)));
    }
}
