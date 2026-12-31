//! Pictures from the computer, straight into the memory of the screen's pictures: no processor touches a pixel. Sound comes
//! beside them, on the same endpoint.
//!
//! An interface of its own, beside the link: class `0xFF`, subclass `0x93`, protocol 2, with the bulk endpoint 2.
//! The computer first sends the vendor request 1 to the interface, without data (`bmRequestType` `0x41`), and again
//! whenever something did not go through whole. Then units follow, one after the other. Each begins with a packet of 512
//! bytes, the head: the 8 bytes `H92 unit`, the kind and a value, 32 bits each, low byte first.
//!
//! | Kind | | Value | |
//! |---|---|---|---|
//! | 0 | Picture | 0 | 153600 bytes follow the head: 240 x 320 pixels, RGB565, low byte first, turned as [`Frame`] has them |
//! | 1 | Sound | samples | Up to 248 are in the head itself: 48000 a second, signed, 16 bits, low byte first, one channel |
//! | 2 | Check of the sound | samples | Not played. Each is the number of samples since the request 1, its low 16 bits |
//! | 3 | Check of a picture | any | Not shown. Each 32 bits are the value |
//!
//! A packet that should be a head and is none is left out. The vendor request 4 (`0xC1`) gives what the checks found:
//! [`Check`].
use super::composite::{self, Descriptors, Function};
use super::sound::Speaker;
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

const CLASS: [u8; 3] = [0xFF, 0x93, 2];
const BEGIN: u8 = 1;
const LENGTH: usize = 2 * PIXELS;
/// To the computer: [`State`]
const TELL: u8 = 2;
/// To the computer: [`Check`]
const CHECK: u8 = 4;
/// Bytes of a picture in one DMA. The camera was seen to take 65536 at once, and not a whole picture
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
/// last of these; bytes in the DMA that is due; bytes of the picture that is coming, without the DMA that runs; whole pictures; then the
/// registers rUDC_EP12DMA, rEP12_CTRL, rUDC_IRQ_FLAG, rUDC_IRQ_ENABLE, rDLCIF_UDLC and rDLCIE_UDLC.
pub type State = [u32; 12];

/// Before another program takes the memory: no DMA writes to it any more, and the lamp is off.
#[cfg(target_os = "none")]
pub(super) fn stop() {
    lamp::set(false);
    super::disconnect();
}

const MARK: [u8; 8] = *b"H92 unit";
const SAMPLES_AT: usize = 16;
/// Aligned for the DMA, and so that it shares no line of the cache
#[repr(C, align(64))]
struct Head([u8; LONG_UNIT]);
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Picture,
    Sound,
    CheckSound,
    CheckPicture,
}
impl Head {
    fn word(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.0[at..at + 4].try_into().unwrap())
    }
    fn kind(&self) -> Option<Kind> {
        let kinds = [Kind::Picture, Kind::Sound, Kind::CheckSound, Kind::CheckPicture];
        let kind = *kinds.get(self.word(8) as usize)?;
        let sound = matches!(kind, Kind::Sound | Kind::CheckSound);
        let fits = !sound || self.word(12) as usize <= (LONG_UNIT - SAMPLES_AT) / 2;
        (self.0[..8] == MARK && fits).then_some(kind)
    }
    fn samples(&self) -> &[u8] {
        &self.0[SAMPLES_AT..][..2 * self.word(12) as usize]
    }
}

/// What the units have been since the last request to begin
#[derive(Clone, Copy, Default)]
pub struct Check {
    /// Units with checked sound, their samples, and those that were not as they should
    units: u32,
    samples: u32,
    wrong: u32,
    /// The longest time between two such units, in microseconds
    gap: u32,
    /// Pictures for the check, and those that were not as they should
    pictures: u32,
    wrong_pictures: u32,
    /// Packets that should have been a head
    no_heads: u32,
    /// Units with sound to be played
    played: u32,
}
impl Check {
    fn sound(&mut self, d: &[u8]) {
        self.units += 1;
        for s in d.as_chunks().0 {
            self.wrong += (u16::from_le_bytes(*s) != self.samples as u16) as u32;
            self.samples += 1;
        }
    }
    fn answer(&self) -> [u8; 32] {
        let c = self;
        let mut d = [0; 32];
        let all = [
            c.units,
            c.samples,
            c.wrong,
            c.gap,
            c.pictures,
            c.wrong_pictures,
            c.no_heads,
            c.played,
        ];
        let (words, _) = d.as_chunks_mut();
        words.iter_mut().zip(all).for_each(|(to, w)| *to = w.to_le_bytes());
        d
    }
}

/// What has come, and what follows from that: all but the controller, the lamp and the clock. `T` is the place of a picture.
struct Flow<T> {
    /// Where the controller writes
    coming: T,
    other: T,
    /// The computer has said that whole units follow
    begun: bool,
    /// A picture's pieces are due, for the screen or for the check. `None`: a head
    picture: Option<Kind>,
    /// Of the picture that is coming
    filled: usize,
    /// `other` was not shown yet
    new: bool,
    received: u32,
    lit: bool,
}
#[derive(Debug, PartialEq)]
enum Begin {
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
            picture: None,
            filled: 0,
            new: false,
            received: 0,
            lit: false,
        }
    }
    /// The length of the next DMA
    fn due(&self) -> usize {
        if self.picture.is_some() {
            PIECE
        } else {
            LONG_UNIT
        }
    }
    /// Whole units follow. `left`: what the DMA has still to move, if one runs
    fn begin(&mut self, left: Option<usize>) -> Begin {
        if self.begun && self.picture.is_none() && left == Some(LONG_UNIT) {
            return Begin::Ready;
        }
        (self.begun, self.picture, self.filled) = (true, None, 0);
        Begin::Anew
    }
    fn head(&mut self, kind: Option<Kind>) {
        self.picture = kind.filter(|k| matches!(k, Kind::Picture | Kind::CheckPicture));
    }
    /// A piece of a picture is there. Whether it was the last one of a picture for the check
    fn piece(&mut self) -> bool {
        self.filled += PIECE;
        if self.filled < LENGTH {
            return false;
        }
        self.filled = 0;
        if self.picture.take() == Some(Kind::CheckPicture) {
            return true;
        }
        core::mem::swap(&mut self.coming, &mut self.other);
        self.new = true;
        self.received += 1;
        false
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
    head: Box<Head>,
    check: Check,
    /// The last unit with checked sound
    checked: Option<Instant>,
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
            head: Box::new(Head([0; LONG_UNIT])),
            check: Check::default(),
            checked: None,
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
            // SAFETY: nobody else has `coming` or `head`, and they are never freed
            let _ = unsafe {
                let to = match f.picture {
                    None => self.head.0.as_mut_ptr(),
                    Some(_) => f.coming.0.as_mut_ptr().cast::<u8>().add(f.filled),
                };
                receive_long(to, f.due())
            };
        }
    }
    fn begin(&mut self) -> bool {
        let Some((_, flow)) = &mut self.parts else { return false };
        let left = long_active().then(long_left);
        let begin = flow.begin(left);
        (self.check, self.checked) = (Check::default(), None);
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
    /// A head is there.
    fn unit(&mut self) {
        let Some((_, flow)) = &mut self.parts else { return };
        let kind = self.head.kind();
        flow.head(kind);
        match kind {
            None => self.check.no_heads += 1,
            Some(Kind::Sound) => {
                self.check.played += 1;
                if let Some(s) = &mut self.speaker {
                    s.play(self.head.samples());
                }
            }
            Some(Kind::CheckSound) => {
                self.check.sound(self.head.samples());
                if let Some(t) = self.checked.replace(Instant::now()) {
                    self.check.gap = self.check.gap.max(t.elapsed().0 as u32);
                }
            }
            Some(_) => {}
        }
    }
    fn check_picture(&mut self) {
        let Some((_, flow)) = &mut self.parts else { return };
        // SAFETY: the picture is as long, and aligned for the DMA
        let words = unsafe { core::slice::from_raw_parts(flow.coming.0.as_ptr().cast::<u32>(), LENGTH / 4) };
        // Some of each packet, as the interrupt must be short
        let right = words.iter().step_by(64).all(|w| *w == self.head.word(12)) && words.last() == words.first();
        self.check.pictures += 1;
        self.check.wrong_pictures += !right as u32;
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
        let (piece, filled) = self.parts.as_ref().map_or((0, 0), |(_, f)| (f.due(), f.filled));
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
            (flow.begun, flow.picture, flow.filled) = (false, None, 0);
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
        } else if r.request == CHECK {
            x.accept_with(&self.check.answer())
        } else {
            x.reject()
        };
    }
    fn control_out(&mut self, x: ControlOut<Bus>) {
        let r = *x.request();
        if !self.is_there() || !is_for(&r, self.interface) {
            return;
        }
        let good = r.request == BEGIN && self.begin();
        let _ = if good { x.accept() } else { x.reject() };
    }
    fn endpoint_out(&mut self, _: EndpointAddress) {
        let Some((endpoint, flow)) = &mut self.parts else {
            return;
        };
        if long_received().is_some() {
            if flow.picture.is_none() {
                self.unit();
            } else if flow.piece() {
                self.check_picture();
            }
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
    use alloc::vec::Vec;

    /// The places hold a number instead of a picture.
    fn flow() -> Flow<u8> {
        let mut f = Flow::new(0, 0);
        assert_eq!(f.begin(None), Begin::Anew);
        f
    }
    fn whole(f: &mut Flow<u8>, kind: Kind, picture: u8) -> bool {
        f.coming = picture;
        assert_eq!(f.due(), LONG_UNIT);
        f.head(Some(kind));
        let ends: Vec<_> = (0..3).map(|_| f.piece()).collect();
        assert_eq!(ends[..2], [false; 2]);
        ends[2]
    }
    fn shown(f: &mut Flow<u8>) -> Option<u8> {
        let mut place = 0;
        f.next(&mut place).then_some(place)
    }
    fn head(kind: u32, value: u32) -> Head {
        let mut h = Head([0; LONG_UNIT]);
        h.0[..8].copy_from_slice(&MARK);
        h.0[8..12].copy_from_slice(&kind.to_le_bytes());
        h.0[12..16].copy_from_slice(&value.to_le_bytes());
        h
    }
    #[test]
    fn heads() {
        let kinds = [0, 1, 2, 3, 4].map(|k| head(k, 248).kind());
        let all = [Kind::Picture, Kind::Sound, Kind::CheckSound, Kind::CheckPicture];
        assert_eq!(kinds[..4], all.map(Some));
        assert_eq!((kinds[4], head(1, 249).kind()), (None, None));
        assert_eq!((head(1, 248).samples().len(), head(1, 0).samples().len()), (496, 0));
        let mut h = head(0, 0);
        h.0[7] = 0;
        assert_eq!(h.kind(), None);
    }
    #[test]
    fn three_pieces_make_a_picture() {
        let mut f = flow();
        f.coming = 1;
        f.head(Some(Kind::Picture));
        for filled in [PIECE, 2 * PIECE] {
            assert!(!f.piece());
            assert_eq!((f.due(), f.filled, shown(&mut f)), (PIECE, filled, None));
        }
        assert!(!f.piece());
        assert_eq!((f.due(), f.filled, f.received), (LONG_UNIT, 0, 1));
        assert_eq!((shown(&mut f), shown(&mut f)), (Some(1), None));
    }
    #[test]
    fn the_newest_is_kept() {
        let mut f = flow();
        for i in 1..=3 {
            whole(&mut f, Kind::Picture, i);
            // Sound, or what is no head, between two
            f.head([Some(Kind::Sound), None][i as usize % 2]);
        }
        // Part of another does not touch it, and one for the check neither
        assert!(whole(&mut f, Kind::CheckPicture, 9));
        f.head(Some(Kind::Picture));
        f.piece();
        assert_eq!((shown(&mut f), shown(&mut f), f.received), (Some(3), None, 3));
    }
    #[test]
    fn begun_again_after_a_part() {
        let mut f = flow();
        assert_eq!(f.begin(Some(LONG_UNIT)), Begin::Ready);
        // Within the head, before the first piece, and after it
        assert_eq!(f.begin(Some(0)), Begin::Anew);
        f.head(Some(Kind::Picture));
        assert_eq!(f.begin(Some(PIECE)), Begin::Anew);
        f.head(Some(Kind::Picture));
        f.piece();
        assert_eq!(f.begin(Some(PIECE)), Begin::Anew);
        whole(&mut f, Kind::Picture, 5);
        assert_eq!(shown(&mut f), Some(5));
    }
    #[test]
    fn numbered_samples() {
        let mut c = Check::default();
        let from = |a: u32| (a..a + 248).flat_map(|i| (i as u16).to_le_bytes()).collect::<Vec<u8>>();
        (0..300).for_each(|i| c.sound(&from(248 * i)));
        assert_eq!((c.units, c.samples, c.wrong), (300, 74_400, 0));
        // Zeros, but for the one that should be 0; then one that was lost before
        c.sound(&[0; 496]);
        assert_eq!(c.wrong, 248);
        c.sound(&from(74_400 + 2 * 248));
        assert_eq!(c.wrong, 496);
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
