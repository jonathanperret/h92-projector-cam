//! The link in an app: who answers which requests. What they are, and their numbers, are in [`wire`].
//!
//! **To add requests**: a type with [`Part`], a field for it in [`Parts`], and a line with its numbers in [`Parts::of`].
//! Then the table in [`wire`], and `tools/usb_link.py`.
pub(crate) mod wire;

use super::composite::{Descriptors, Function, Kept};
use super::{Bus, Ring};
use alloc::vec::Vec;
use gpcv2247f::usb::{large_data, LARGE};
use usb_device::class_prelude::*;
pub(crate) use wire::Leave;
use wire::{hello, is_for, CLASS, HELLO, LEAVE, PRINTED, TEXT};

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
}
impl Parts {
    /// Who answers this request number
    fn of(&mut self, request: u8) -> Option<&mut dyn Part> {
        match request {
            0x00..=0x0F => Some(&mut self.basics),
            _ => None,
        }
    }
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
            HELLO => Some(hello(LARGE as u16).into()),
            PRINTED => {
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
            (TEXT, _) if data.len() <= self.received.room() => data.iter().for_each(|b| self.received.push(*b)),
            (LEAVE, _) => {
                let to = Leave::of(value);
                // The computer has its answer by then
                self.leave = to.map(|to| (to, 10)).or(self.leave);
                return to.is_some();
            }
            _ => return false,
        }
        true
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
        Link {
            interface: 0,
            parts: Parts { basics },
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
}
impl UsbClass<Bus> for Link {
    fn control_in(&mut self, x: ControlIn<Bus>) {
        let r = *x.request();
        if !is_for(&r, self.interface) {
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
        if !is_for(&r, self.interface) {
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
