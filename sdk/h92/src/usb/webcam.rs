//! The camera as a webcam: the USB video class 1.0 (UVC), with pictures as JPEG files (MJPEG). The controller cuts them
//! into packets and writes the header of each (`soc/usb.md`).
use super::composite::{Descriptors, Function, Kept};
use super::{Bus, Speed};
use alloc::vec::Vec;
use gpcv2247f::usb::{speed, VIDEO_SIZES};
use usb_device::class_prelude::*;
use usb_device::control::{Recipient, RequestType};
use usb_device::endpoint::{IsochronousSynchronizationType, IsochronousUsageType};
use usb_device::UsbError;

/// Width and height of its pictures
pub const SIZE: (u16, u16) = (960, 720);
/// The most that a picture may have, as computers want to know it
const LARGEST: u32 = SIZE.0 as u32 * SIZE.1 as u32 * 2;

/// The time from one picture to the next, in units of 100 ns. At full speed there is room for 500 kB a second.
const fn interval(speed: Speed) -> u32 {
    match speed {
        Speed::Full => 1_000_000,
        Speed::High => 333_333,
    }
}
/// The settings of the second interface from 1 on, by the size of their packets
fn settings(speed: Speed) -> &'static [u16] {
    match speed {
        Speed::Full => &VIDEO_SIZES[..2],
        Speed::High => &VIDEO_SIZES,
    }
}

/// The time of a picture, and all that the computer can choose from, which is one thing (4.3.1.1)
fn choice(speed: Speed) -> [u8; 26] {
    let mut d = [0; 26];
    // Format 1, frame 1
    (d[2], d[3]) = (1, 1);
    d[4..8].copy_from_slice(&interval(speed).to_le_bytes());
    d[18..22].copy_from_slice(&LARGEST.to_le_bytes());
    let packet = settings(speed).last().copied().unwrap_or(0);
    d[22..].copy_from_slice(&(packet as u32).to_le_bytes());
    d
}

pub(crate) struct Webcam {
    interface: u8,
    end: EndpointIn<'static, Bus>,
    on: bool,
    /// The app's last picture, the one that goes, and one that has gone. The app frees that one: the interrupt must do
    /// without the heap, since it also works after a panic.
    next: Option<Vec<u8>>,
    going: Option<Vec<u8>>,
    gone: Option<Vec<u8>>,
    kept: Kept,
}
impl Webcam {
    pub fn new(bus: &'static UsbBusAllocator<Bus>) -> Webcam {
        const VIDEO: u8 = 0x85;
        let kind = EndpointType::Isochronous {
            synchronization: IsochronousSynchronizationType::Asynchronous,
            usage: IsochronousUsageType::Data,
        };
        let end = bus.alloc(Some(VIDEO.into()), kind, VIDEO_SIZES[1], 1);
        Webcam {
            interface: 0,
            end: end.expect("only the webcam uses it"),
            on: false,
            next: None,
            going: None,
            gone: None,
            kept: Kept::default(),
        }
    }
    /// Whether a computer takes pictures now. Called by the app, not in the interrupt.
    pub fn is_on(&mut self) -> bool {
        self.gone = None;
        if !self.on {
            self.next = None;
        }
        self.on
    }
    /// There is room for another picture.
    pub fn is_ready(&self) -> bool {
        self.on && self.next.is_none()
    }
    /// The app's next picture; it replaces one that has not begun.
    pub fn give(&mut self, file: Vec<u8>) {
        self.gone = None;
        self.next = Some(file);
    }
}
impl UsbClass<Bus> for Webcam {
    fn control_in(&mut self, x: ControlIn<Bus>) {
        let r = *x.request();
        if !self.is_choice(&r) {
            return;
        }
        const GET_CUR: u8 = 0x81;
        const GET_LEN: u8 = 0x85;
        const GET_INFO: u8 = 0x86;
        const GET_DEF: u8 = 0x87;
        let d = choice(speed());
        match r.request {
            GET_LEN => self.kept.answer(x, [d.len() as u8, 0].into()),
            // It can be read and written
            GET_INFO => self.kept.answer(x, [3].into()),
            GET_CUR..=GET_DEF => self.kept.answer(x, d.into()),
            _ => {}
        }
    }
    fn control_out(&mut self, x: ControlOut<Bus>) {
        const SET_CUR: u8 = 1;
        if self.is_choice(x.request()) && x.request().request == SET_CUR {
            // There is nothing to choose: the computer reads what it gets
            let _ = x.accept();
        }
    }
}
impl Webcam {
    /// A request about the choice of pictures, to be tried or to be used
    fn is_choice(&self, r: &control::Request) -> bool {
        (r.request_type, r.recipient) == (RequestType::Class, Recipient::Interface)
            && r.index == self.interface as u16 + 1
            && matches!(r.value, 0x100 | 0x200)
    }
}
impl Function for Webcam {
    fn interfaces(&self) -> u8 {
        2
    }
    fn place(&mut self, first: u8) {
        self.interface = first;
    }
    fn describe(&self, d: &mut Descriptors) {
        /// Descriptors of the class, of an interface
        const CLASS: u8 = 0x24;
        const VIDEO: u8 = 14;
        let (control, stream, speed) = (self.interface, self.interface + 1, d.speed());
        let [size_0, size_1] = [SIZE.0, SIZE.1].map(u16::to_le_bytes);
        let largest = LARGEST.to_le_bytes();
        let every = interval(speed).to_le_bytes();
        let bits = (LARGEST / 4 * 8).to_le_bytes();

        d.association(control, 2, [VIDEO, 3, 0]);
        // From the camera (1) to USB (2): no controls. 1.0; length of the three; a clock of 6 MHz, as the stock webcam
        d.interface(control, 0, [VIDEO, 1, 0]);
        d.write(CLASS, &[1, 0, 1, 13 + 17 + 9, 0, 0x80, 0x8D, 0x5B, 0, 1, stream]);
        d.write(CLASS, &[2, 1, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0]);
        d.write(CLASS, &[3, 2, 1, 1, 0, 1, 0]);

        d.interface(stream, 0, [VIDEO, 2, 0]);
        let end = u8::from(self.end.address());
        // One format; length of the four; nothing special
        d.write(CLASS, &[1, 1, 14 + 11 + 30 + 6, 0, end, 0, 2, 0, 0, 0, 1, 0]);
        // Format 1 is MJPEG, with one size
        d.write(CLASS, &[6, 1, 1, 0, 1, 0, 0, 0, 0]);
        let frame = [
            &[7, 1, 0][..],
            &size_0,
            &size_1,
            &bits,
            &bits,
            &largest,
            &every,
            &[1],
            &every,
        ];
        d.write(CLASS, &frame.concat());
        // Colours as in JPEG files: BT.709 primaries and transfer, BT.601 matrix
        d.write(CLASS, &[13, 1, 1, 4]);
        for (i, size) in settings(speed).iter().enumerate() {
            d.interface(stream, i as u8 + 1, [VIDEO, 2, 0]);
            d.endpoint(&self.end, *size, 1, &[]);
        }
    }
    fn setting(&mut self, bus: &Bus, interface: u8, setting: u8) {
        if interface == self.interface + 1 {
            self.on = setting != 0;
            if !self.on {
                bus.stop_pictures();
            }
        }
    }
    fn work(&mut self, bus: &Bus) {
        if bus.picture_moves() {
            return;
        }
        if self.gone.is_none() {
            self.gone = self.going.take();
        }
        if !self.on || self.going.is_some() {
            return;
        }
        if let Some(file) = self.next.take() {
            // SAFETY: `going` keeps the file until `picture_moves` is false, and leaves the bus before it is freed
            match unsafe { bus.send_picture(&file) } {
                Ok(()) => self.going = Some(file),
                Err(UsbError::WouldBlock) => self.next = Some(file),
                Err(_) => self.gone = Some(file),
            }
        }
    }
}

/// Makes the pictures of the size that the bus can carry.
#[derive(Clone, Copy, Debug)]
pub(super) struct Quality(u8);
impl Quality {
    pub const FIRST: Quality = Quality(60);
    /// The quality of the next picture, after one of `len` bytes
    pub fn next(self, len: usize, speed: Speed) -> Quality {
        let most = match speed {
            // 10 a second, of the 500 kB that there is room for
            Speed::Full => 45_000,
            Speed::High => 150_000,
        };
        let q = match len {
            n if n > most => self.0 - (self.0 / 6).max(1),
            n if n < most * 3 / 4 => self.0 + 2,
            _ => self.0,
        };
        Quality(q.clamp(10, 85))
    }
    pub fn value(self) -> u8 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_the_computer_can_choose() {
        let d = choice(Speed::Full);
        assert_eq!(d[..8], [0, 0, 1, 1, 0x40, 0x42, 0x0F, 0]);
        assert_eq!(d[18..], [0, 0x18, 0x15, 0, 0, 2, 0, 0]);
        assert_eq!(choice(Speed::High)[22..], [0, 4, 0, 0]);
    }
    #[test]
    fn quality_follows_the_size() {
        // A picture whose size goes with its quality
        let end = |per_step: usize| {
            (0..100)
                .fold(Quality::FIRST, |q, _| q.next(q.0 as usize * per_step, Speed::Full))
                .0 as usize
                * per_step
        };
        assert!((33_750..=45_000).contains(&end(1000)) && (33_750..=45_000).contains(&end(2500)));
        assert_eq!(end(100), 8500);
    }
}
