//! The link: what our own programs on the computer ask of the camera (`tools/usb_link.py`), by control requests to an
//! interface of its own. It needs no driver, and no endpoint but 0.
//!
//! The interface has the class `0xFF`, subclass `0x92`, protocol [`VERSION`]: a program finds its number by these, as it
//! may change with the other functions. A request is of the type *vendor*, for the *interface*: `bmRequestType` `0xC1`
//! to the computer and `0x41` from it, `wIndex` the number of the interface.
//!
//! | `bRequest` | Way | `wValue` | Data |
//! |---|---|---|---|
//! | `0x00` | in | 0 | `H92`, [`VERSION`], then the most that a request can bring, 2 bytes: 4096 |
//! | `0x01` | in | 0 | What was printed since the last time, up to the length asked for; none if there is nothing |
//! | `0x02` | out | 0 | Text for the app ([`super::Usb::read`]) |
//! | `0x03` | out | 1: for the loader; 2: for the BootROM's download mode | None. The app is left 0.1 s later |
//! | `0x10` to `0x1F` | | | Kept for the loader |
//! | `0x20` to `0x2F` | | | The picture of the screen, presses of keys: [`crate::remote`] |
//! | `0x30` to `0x3F` | | | Pictures to show, and the lamp: the same |
//! | `0x40` to `0x4F` | | | The clock: the same |
//! | `0x80` to `0xFF` | | | For apps |
//!
//! Numbers of more than one byte have their low byte first. An answer can have up to 65535 bytes, a request 4096. A
//! request that is refused, or that nobody knows, ends in a stall.
//!
//! **To add requests**: a type with [`Part`], a field for it in [`Parts`], and a line with its numbers in [`Parts::of`].
//! Then the table above, and `tools/usb_link.py`.
use super::composite::{Descriptors, Function, Kept};
use super::{Bus, Ring};
use crate::remote;
use alloc::vec::Vec;
use gpcv2247f::usb::{large_data, LARGE};
use usb_device::class_prelude::*;
use usb_device::control::{Recipient, Request, RequestType};

/// Changes when a request does what it did not do before
pub const VERSION: u8 = 1;
const CLASS: [u8; 3] = [0xFF, 0x92, VERSION];
/// What the computer has sent and the app has not read
const RECEIVED: usize = 512;

/// Answers some of the request numbers. In the interrupt: nothing here may wait.
pub(crate) trait Part {
    /// An answer for the computer: more than `most` bytes are cut off. `None`: refused
    fn give(&mut self, request: u8, value: u16, most: usize) -> Option<Vec<u8>>;
    /// What the computer sends. False: refused
    fn take(&mut self, request: u8, value: u16, data: &[u8]) -> bool;
}
struct Parts {
    basics: Basics,
    remote: Remote,
}
impl Parts {
    /// Who answers this request number
    fn of(&mut self, request: u8) -> Option<&mut dyn Part> {
        match request {
            0x00..=0x0F => Some(&mut self.basics),
            0x20..=0x4F => Some(&mut self.remote),
            _ => None,
        }
    }
}

/// Where to go from the app
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Leave {
    Loader,
    DownloadMode,
}

/// Requests `0x00` to `0x0F`
struct Basics {
    printed: Ring,
    received: Ring,
    /// And in how many calls of [`Link::leave_now`]
    leave: Option<(Leave, u8)>,
}
impl Part for Basics {
    fn give(&mut self, request: u8, _: u16, most: usize) -> Option<Vec<u8>> {
        match request {
            0x00 => Some([&b"H92"[..], &[VERSION], &(LARGE as u16).to_le_bytes()].concat()),
            0x01 => {
                let mut text = alloc::vec![0; self.printed.len.min(most)];
                self.printed.take(&mut text);
                Some(text)
            }
            _ => None,
        }
    }
    fn take(&mut self, request: u8, value: u16, data: &[u8]) -> bool {
        match (request, value) {
            // All of it or nothing: the computer tries again
            (0x02, _) if data.len() <= self.received.room() => data.iter().for_each(|b| self.received.push(*b)),
            (0x03, 1) => self.leave_for(Leave::Loader),
            (0x03, 2) => self.leave_for(Leave::DownloadMode),
            _ => return false,
        }
        true
    }
}
impl Basics {
    fn leave_for(&mut self, to: Leave) {
        // The computer has its answer by then
        self.leave = Some((to, 10));
    }
}

/// Requests `0x20` to `0x4F`. Its state is not here, since the drivers of the screen and of the keys need it too
struct Remote;
impl Part for Remote {
    fn give(&mut self, request: u8, value: u16, most: usize) -> Option<Vec<u8>> {
        remote::give(request, value, most)
    }
    fn take(&mut self, request: u8, value: u16, data: &[u8]) -> bool {
        remote::take(request, value, data)
    }
}

pub(crate) struct Link {
    interface: u8,
    parts: Parts,
    kept: Kept,
}
impl Link {
    pub fn new() -> Link {
        let basics = Basics {
            printed: Ring::new(super::QUEUE),
            received: Ring::new(RECEIVED),
            leave: None,
        };
        remote::open();
        Link {
            interface: 0,
            parts: Parts { basics, remote: Remote },
            kept: Kept::default(),
        }
    }
    /// What is printed, until the computer asks for it
    pub fn printed(&mut self) -> &mut Ring {
        &mut self.parts.basics.printed
    }
    /// What the computer has sent for the app
    pub fn received(&mut self) -> &mut Ring {
        &mut self.parts.basics.received
    }
    /// Where the computer wants the camera to go, when it is time. To be called every 10 ms.
    pub fn leave_now(&mut self) -> Option<Leave> {
        let (to, calls) = self.parts.basics.leave.as_mut()?;
        *calls = calls.saturating_sub(1);
        (*calls == 0).then_some(*to)
    }
    fn is_for_us(&self, r: &Request) -> bool {
        (r.request_type, r.recipient) == (RequestType::Vendor, Recipient::Interface) && r.index == self.interface as u16
    }
}
impl UsbClass<Bus> for Link {
    fn control_in(&mut self, x: ControlIn<Bus>) {
        let r = *x.request();
        if !self.is_for_us(&r) {
            return;
        }
        let part = self.parts.of(r.request);
        match part.and_then(|p| p.give(r.request, r.value, r.length as usize)) {
            Some(d) => self.kept.answer(x, d),
            None => _ = x.reject(),
        }
    }
    fn control_out(&mut self, x: ControlOut<Bus>) {
        let r = *x.request();
        if !self.is_for_us(&r) {
            return;
        }
        let taken = self.parts.of(r.request).is_some_and(|p| {
            if r.length > 0 {
                return p.take(r.request, r.value, x.data());
            }
            large_data(|d| p.take(r.request, r.value, d))
        });
        let _ = if taken { x.accept() } else { x.reject() };
    }
}
impl Function for Link {
    fn interfaces(&self) -> u8 {
        1
    }
    fn place(&mut self, first: u8) {
        self.interface = first;
    }
    fn describe(&self, d: &mut Descriptors) {
        d.interface(self.interface, 0, CLASS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_both_ways() {
        let mut link = Link::new();
        let p = link.parts.of(1).unwrap();
        assert_eq!(p.give(1, 0, 64), Some(vec![]));
        assert!(p.take(2, 0, b"abc") && !p.take(2, 0, &[0; RECEIVED]));
        assert!(!p.take(3, 9, &[]) && p.give(9, 0, 64).is_none());
        b"0123456789".iter().for_each(|b| link.printed().push(*b));
        assert_eq!(link.received().front(), b"abc");
        let p = link.parts.of(1).unwrap();
        assert_eq!(p.give(1, 0, 4), Some(b"0123".to_vec()));
        assert_eq!(p.give(1, 0, 64), Some(b"456789".to_vec()));
        assert!(link.parts.of(0x70).is_none());
    }
}
