//! Requests `0x10` to `0x1F` of the link: an app comes to the memory in pieces, is checked, and starts; and the memory and the
//! registers can be read and written. The program around it keeps the image ([`Store`]), and does what [`Load::due`] says.
use crate::{memory, wire::*};
use versions::{word, Crc};

/// The room for the image under way.
pub trait Store {
    /// The largest image that would fit now
    fn room(&self) -> usize;
    /// Room for an image of this size, all zeros, with [`TAIL`](gpcv2247f::mem::TAIL) words behind it. The one before is
    /// forgotten. False: there is not enough
    fn begin(&mut self, size: usize) -> bool;
    /// The image: nothing if none has begun
    fn image(&mut self) -> &mut [u8];
}

/// Why the last request of these was refused: the first byte of the answer to [`IMAGE`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Trouble {
    #[default]
    None = 0,
    /// No image has begun
    NoImage = 1,
    WrongCrc = 2,
    TooLarge = 3,
    /// Outside of the image, or of what may be read or written
    Outside = 4,
    /// The image is being used
    Busy = 5,
}

/// How the image starts
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Start {
    entry: u32,
    /// Only after so many seconds without a request; 0: at once
    quiet: u16,
}

#[derive(Default)]
pub struct Load<S> {
    pub store: S,
    /// Nobody may change the image, nor start it
    pub locked: bool,
    trouble: Trouble,
    start: Option<Start>,
    /// Of the memory, for [`READ`]
    address: u32,
}

impl<S: Store> Load<S> {
    pub fn new(store: S) -> Load<S> {
        Load {
            store,
            locked: false,
            trouble: Trouble::None,
            start: None,
            address: 0,
        }
    }
    /// Writes the answer for the computer into `to`, which is as long as the computer asks for; how long it is. `None`: refused
    pub fn give(&mut self, request: u8, value: u16, to: &mut [u8]) -> Option<usize> {
        match request {
            IMAGE => {
                let mut a = [0; 12];
                a[0] = self.trouble as u8;
                a[4..8].copy_from_slice(&(self.store.room() as u32).to_le_bytes());
                a[8..].copy_from_slice(&(self.store.image().len() as u32).to_le_bytes());
                let n = to.len().min(a.len());
                to[..n].copy_from_slice(&a[..n]);
                Some(n)
            }
            READ => {
                let at = self.address.checked_add(value as u32 * UNIT as u32);
                let Some(at) = at.filter(|at| memory::may_read(*at, to.len())) else {
                    self.refuse(Trouble::Outside);
                    return None;
                };
                memory::read(at, to);
                Some(to.len())
            }
            _ => None,
        }
    }
    /// What the computer sends. False: refused
    pub fn take(&mut self, request: u8, value: u16, data: &[u8]) -> bool {
        if self.locked && matches!(request, BEGIN | PUT | START) {
            return self.refuse(Trouble::Busy);
        }
        match (request, data.len()) {
            (BEGIN, 4) => {
                self.start = None;
                let size = word(data, 0) as usize;
                if size == 0 || size > self.store.room() || !self.store.begin(size) {
                    return self.refuse(Trouble::TooLarge);
                }
            }
            (PUT, n) => {
                self.start = None;
                let image = self.store.image();
                if image.is_empty() {
                    return self.refuse(Trouble::NoImage);
                }
                let at = value as usize * UNIT;
                let Some(to) = image.get_mut(at..).and_then(|d| d.get_mut(..n)) else {
                    return self.refuse(Trouble::Outside);
                };
                to.copy_from_slice(data);
            }
            (START, 8) => {
                self.start = None;
                let (entry, crc) = (word(data, 0), word(data, 4));
                let image = self.store.image();
                if image.is_empty() {
                    return self.refuse(Trouble::NoImage);
                }
                if !entry.is_multiple_of(4) || entry as usize >= image.len() {
                    return self.refuse(Trouble::Outside);
                }
                if crc_of(image) != crc {
                    return self.refuse(Trouble::WrongCrc);
                }
                self.start = Some(Start { entry, quiet: value });
            }
            (ADDRESS, 4) => self.address = word(data, 0),
            (WRITE, 8..) => {
                let (at, data) = (word(data, 0), &data[4..]);
                if !memory::may_write(at, data.len()) {
                    return self.refuse(Trouble::Outside);
                }
                memory::write(at, data);
            }
            _ => return false,
        }
        self.trouble = Trouble::None;
        true
    }
    fn refuse(&mut self, trouble: Trouble) -> bool {
        self.trouble = trouble;
        false
    }
    /// The entry point, if the image is to start now. `quiet`: milliseconds since the last request of the link; the answer to
    /// that one has gone when some have passed.
    pub fn due(&self, quiet: u64) -> Option<u32> {
        let s = self.start.filter(|_| !self.locked)?;
        (quiet >= (s.quiet as u64 * 1000).max(ANSWER_GONE)).then_some(s.entry)
    }
}

/// Milliseconds
pub const ANSWER_GONE: u64 = 100;

/// Feeds the watchdog: five megabytes take a while.
pub fn crc_of(d: &[u8]) -> u32 {
    let mut crc = Crc::new();
    for part in d.chunks(0x1_0000) {
        #[cfg(target_os = "none")]
        gpcv2247f::system::feed_watchdog();
        crc.add(part);
    }
    crc.value()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Heap(Vec<u8>);
    impl Store for Heap {
        fn room(&self) -> usize {
            1000
        }
        fn begin(&mut self, size: usize) -> bool {
            self.0 = vec![0; size];
            true
        }
        fn image(&mut self) -> &mut [u8] {
            &mut self.0
        }
    }
    type L = Load<Heap>;
    fn start(l: &mut L, entry: u32, crc: u32, quiet: u16) -> bool {
        l.take(START, quiet, &[entry.to_le_bytes(), crc.to_le_bytes()].concat())
    }
    fn trouble(l: &mut L) -> u8 {
        let mut a = [9; 64];
        assert_eq!(l.give(IMAGE, 0, &mut a), Some(12));
        assert_eq!(word(&a, 4), 1000);
        assert_eq!(word(&a, 8) as usize, l.store.0.len());
        a[0]
    }

    #[test]
    fn an_app() {
        let l = &mut L::default();
        assert!(!l.take(PUT, 0, &[1]) && trouble(l) == 1);
        assert!(!start(l, 0, 0, 0) && trouble(l) == 1);
        for size in [0, 1001, u32::MAX] {
            assert!(!l.take(BEGIN, 0, &size.to_le_bytes()) && trouble(l) == 3);
        }
        assert!(l.take(BEGIN, 0, &600u32.to_le_bytes()) && trouble(l) == 0);
        assert!(l.take(PUT, 1, &[5; 300]));
        assert!(!l.take(PUT, 2, &[5; 100]) && trouble(l) == 4);
        assert!(!l.take(PUT, 3, &[5]) && !l.take(PUT, 0xFFFF, &[5]));
        let whole = [vec![0; 256], vec![5; 300], vec![0; 44]].concat();
        let crc = Crc::of(&whole);
        assert!(!start(l, 0, crc ^ 1, 0) && trouble(l) == 2);
        assert!(!start(l, 2, crc, 0) && !start(l, 600, crc, 0) && trouble(l) == 4);
        assert_eq!(l.due(1_000_000), None);
        assert!(start(l, 8, crc, 0));
        assert_eq!((l.due(50), l.due(100)), (None, Some(8)));
        // Later; and not at all, if the image changes or is in use
        assert!(start(l, 8, crc, 60));
        assert_eq!((l.due(59_999), l.due(60_000)), (None, Some(8)));
        l.locked = true;
        assert!(!l.take(BEGIN, 0, &[1, 0, 0, 0]) && !l.take(PUT, 0, &[1]) && !start(l, 8, crc, 0) && trouble(l) == 5);
        assert_eq!(l.due(60_000), None);
        l.locked = false;
        assert!(l.due(60_000).is_some() && l.take(PUT, 0, &[1]) && l.due(60_000).is_none());
    }
    #[test]
    fn memory_and_registers() {
        let l = &mut L::default();
        assert!(l.take(ADDRESS, 0, &0xB000_0000u32.to_le_bytes()));
        let mut d = [0; 6];
        assert_eq!(l.give(READ, 3, &mut d), Some(6));
        assert_eq!(d, [0, 3, 0, 0xB0, 4, 3]);
        assert_eq!(l.give(READ, 0x8000, &mut d), None);
        assert_eq!(trouble(l), 4);
        assert!(l.take(WRITE, 0, &[0; 8]) && !l.take(WRITE, 0, &[0, 0, 0, 0xB0, 0, 0, 0, 0]));
        assert!(!l.take(WRITE, 0, &[0; 4]) && !l.take(0x1F, 0, &[]) && l.give(0x1F, 0, &mut d).is_none());
    }
}
