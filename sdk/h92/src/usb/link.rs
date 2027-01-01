//! The link in an app: who answers which requests. What they are, and their numbers, are in [`usb_link::wire`].
//!
//! **To add requests**: a type with [`Part`], a field for it in [`Parts`], and a line with its numbers in [`Parts::of`].
//! Then the table in [`usb_link::wire`], and `tools/usb_link.py`.
use super::composite::{Descriptors, Function, Kept};
use super::{Bus, Ring};
use crate::program::{Program, LARGEST, TAIL};
use crate::{remote, Micros};
use alloc::vec::Vec;
use gpcv2247f::usb::{large_data, LARGE};
use usb_device::class_prelude::*;
use usb_link::load::{Load, Store};
use usb_link::wire::{hello, is_for, Leave, CLASS, HELLO, LEAVE, PRINTED, TEXT};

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
    load: Load<Heap>,
    remote: Remote,
}
impl Parts {
    /// Who answers this request number
    fn of(&mut self, request: u8) -> Option<&mut dyn Part> {
        match request {
            0x00..=0x0F => Some(&mut self.basics),
            0x10..=0x1F => Some(&mut self.load),
            0x20..=0x4F => Some(&mut self.remote),
            _ => None,
        }
    }
}

/// Requests `0x00` to `0x0F`
struct Basics {
    printed: Ring,
    received: Ring,
    /// And in how many calls of [`Link::then`]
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
                let to = Leave::of(value).filter(|to| matches!(to, Leave::Loader | Leave::DownloadMode));
                // The computer has its answer by then
                self.leave = to.map(|to| (to, 10)).or(self.leave);
                return to.is_some();
            }
            _ => return false,
        }
        true
    }
}
/// The image under way: its size, and its words with room for `exec`
#[derive(Default)]
struct Heap(Option<(usize, Vec<u32>)>);
impl Store for Heap {
    fn room(&self) -> usize {
        #[cfg(target_os = "none")]
        let free = {
            // What a new image takes the place of counts too
            let had = self.0.as_ref().map_or(0, |i| 4 * i.1.len());
            (crate::heap_free() + had).saturating_sub(0x1_0000)
        };
        #[cfg(not(target_os = "none"))]
        let free = usize::MAX;
        free.min(LARGEST as usize)
    }
    fn begin(&mut self, size: usize) -> bool {
        self.0 = None;
        let words = size.next_multiple_of(16) / 4 + TAIL;
        let mut image = Vec::new();
        if image.try_reserve_exact(words).is_err() {
            return false;
        }
        image.resize(words, 0);
        self.0 = Some((size, image));
        true
    }
    fn image(&mut self) -> &mut [u8] {
        let Some((size, words)) = &mut self.0 else {
            return &mut [];
        };
        // SAFETY: the bytes of the words, of which there are more than `size` / 4
        unsafe { core::slice::from_raw_parts_mut(words.as_mut_ptr().cast(), *size) }
    }
}
/// Requests `0x10` to `0x1F`
impl Part for Load<Heap> {
    fn give(&mut self, request: u8, value: u16, most: usize) -> Option<Vec<u8>> {
        let mut answer = alloc::vec![0; most.min(LARGE)];
        let n = Load::give(self, request, value, &mut answer)?;
        answer.truncate(n);
        Some(answer)
    }
    fn take(&mut self, request: u8, value: u16, data: &[u8]) -> bool {
        Load::take(self, request, value, data)
    }
}

pub(crate) enum Then {
    Leave(Leave),
    Start(Program),
}
/// Requests `0x20` to `0x4F`. Its state is not here, since the drivers of the screen and of the buttons need it too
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
    /// Calls of [`Link::then`] since the last request
    quiet: u64,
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
            quiet: 0,
            parts: Parts {
                basics,
                load: Load::default(),
                remote: Remote,
            },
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
    /// Time since the last request
    pub fn quiet(&self) -> Micros {
        Micros::from_millis(10 * self.quiet)
    }
    /// What the computer wants in the place of the app, when it is time. To be called every 10 ms.
    pub fn then(&mut self) -> Option<Then> {
        self.quiet += 1;
        if let Some(entry) = self.parts.load.due(10 * self.quiet) {
            let (_, image) = self.parts.load.store.0.take()?;
            return Some(Then::Start(Program { entry, image }));
        }
        let (to, calls) = self.parts.basics.leave.as_mut()?;
        *calls = calls.saturating_sub(1);
        (*calls == 0).then_some(Then::Leave(*to))
    }
}
impl UsbClass<Bus> for Link {
    fn control_in(&mut self, x: ControlIn<Bus>) {
        let r = *x.request();
        if !is_for(&r, self.interface) {
            return;
        }
        self.quiet = 0;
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
        self.quiet = 0;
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
    #[test]
    fn an_app() {
        let mut link = Link::new();
        let p = link.parts.of(0x11).unwrap();
        assert!(p.take(0x11, 0, &[20, 0, 0, 0]) && p.take(0x12, 0, &[7; 20]));
        assert_eq!(p.give(0x10, 0, 4096).unwrap()[8..], [20, 0, 0, 0]);
        let crc = versions::Crc::of(&[7; 20]).to_le_bytes();
        assert!(p.take(0x13, 0, &[&[4, 0, 0, 0], &crc[..]].concat()));
        assert!((0..9).all(|_| link.then().is_none()));
        let Some(Then::Start(app)) = link.then() else { panic!() };
        assert_eq!((app.entry, app.image.len()), (4, 8 + TAIL));
        assert_eq!(app.image[3..6], [0x0707_0707, 0x0707_0707, 0]);
        assert!(link.then().is_none());
    }
}
