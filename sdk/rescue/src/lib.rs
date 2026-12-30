//! What the rescue program answers and does, without the hardware: `main.rs` has that. The requests are those of the link
//! (`../../usb-link/src/wire.rs`), but for the app's own text, and these:
//!
//! | `bRequest` | Way | `wValue` | Data |
//! |---|---|---|---|
//! | `0x50` | in | 0 | How it stands, 64 bytes: below |
//! | `0x51` | out | 0 | None. The image that was sent with `0x11` and `0x12` is an update, `H92.UPD`: it goes into the slot that the camera needs least, and is the one that starts then. The whole file is checked before anything is erased. The answer comes before the writing: `0x50` tells how it goes |
//! | `0x52` | out | Slot, 0 or 1 | None. The version there is the one that starts from now on. Both must be whole |
//! | `0x53` | out | 0 | `settings`. The settings are blank from now on |
//! | `0x54` | out | 0: at once; or after so many seconds without a request | None. The stock firmware starts as its disk, from a copy in the memory: the way back when this program was started from the memory beside it. Refused unless the flash holds it, whole and unlocked |
//!
//! | Offset | How it stands |
//! |---|---|
//! | 0 | Version of the rescue program, a text of 16 bytes with zeros behind it |
//! | 16 | 1: the flash is laid out for our firmware; 0: nothing can be written |
//! | 17 | 1: this program is in the flash too, and whole |
//! | 18 | 1: it is writing a version |
//! | 19 | What became of the last request that writes ([`Outcome`]) |
//! | 20, 24 | Bytes of the version written; its length |
//! | 28 | Maker, kind and size of the flash chip, 0 |
//! | 32, 48 | For each slot: its state ([`State`]), 0, 0, 0; the version's number, length and CRC-32 |
//!
//! **Only here are requests that change the flash**, and they reach the slots and the settings only: [`versions::Part`] names
//! nothing else.
#![cfg_attr(target_os = "none", no_std)]
use usb_link::load::{crc_of, Load, Store, ANSWER_GONE};
use usb_link::wire::{hello, Leave, HELLO, LEAVE};
use versions::{is_laid_out, make_first, place_for_rescue, Flash, Header, Part, Refusal, Writing, HEADER, SECTOR};

pub const STATUS: u8 = 0x50;
pub const INSTALL: u8 = 0x51;
pub const FIRST: u8 = 0x52;
pub const BLANK_SETTINGS: u8 = 0x53;
pub const DISK: u8 = 0x54;
const LARGEST_REQUEST: u16 = 4096;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Outcome {
    /// Nothing was asked for yet
    #[default]
    None = 0,
    Done = 1,
    /// The flash is not laid out for our firmware: the stock firmware may be there. Nothing was written
    NotOurs = 2,
    /// No file came before. Nothing was written
    NoFile = 3,
    /// The file is something else than an update, or one for another camera. Nothing was written
    Foreign = 4,
    /// The file is damaged. Nothing was written
    Damaged = 5,
    /// The flash did not take it. The other version is as it was
    Failed = 6,
    /// The other version is not whole, so this one may not be touched. Nothing was written
    NotBoth = 7,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum State {
    /// No version that the first stage would look at
    #[default]
    Empty = 0,
    Damaged = 1,
    Whole = 2,
    /// Being written
    Changing = 3,
}

pub struct Rescue<F, S> {
    pub flash: F,
    pub load: Load<S>,
    chip: [u8; 3],
    outcome: Outcome,
    /// The version that is being written, and its length
    writing: Option<Writing>,
    length: usize,
    done: usize,
    /// Of the slots, and whether this program is in the flash. Reading them takes long, so it is kept
    known: Option<([State; 2], bool)>,
    leave: Option<Leave>,
    /// The stock firmware's disk, after so many seconds without a request
    disk: Option<u16>,
}

/// The flash, and what only the camera can tell of it
pub trait Board: Flash {
    /// Whether the stock firmware is there, whole and unlocked, to be started from the memory
    fn has_stock_disk(&self) -> bool;
}

impl<F: Board, S: Store> Rescue<F, S> {
    /// `chip`: maker, kind and size of the flash
    pub fn new(flash: F, chip: [u8; 3], store: S) -> Self {
        Rescue {
            flash,
            load: Load::new(store),
            chip,
            outcome: Outcome::None,
            writing: None,
            length: 0,
            done: 0,
            known: None,
            leave: None,
            disk: None,
        }
    }
    /// Writes the answer for the computer into `to`, which is as long as the computer asks for; how long it is. `None`: refused
    pub fn give(&mut self, request: u8, value: u16, to: &mut [u8]) -> Option<usize> {
        let put = |to: &mut [u8], d: &[u8]| {
            let n = d.len().min(to.len());
            to[..n].copy_from_slice(&d[..n]);
            Some(n)
        };
        match request {
            HELLO => put(to, &hello(LARGEST_REQUEST)),
            STATUS => {
                let s = self.status();
                put(to, &s)
            }
            _ => self.load.give(request, value, to),
        }
    }
    /// What the computer sends. False: refused
    pub fn take(&mut self, request: u8, value: u16, data: &[u8]) -> bool {
        let busy = self.writing.is_some();
        match request {
            LEAVE if !busy => {
                let to = Leave::of(value).filter(|to| *to != Leave::Loader);
                self.leave = to.or(self.leave);
                to.is_some()
            }
            INSTALL | FIRST | BLANK_SETTINGS if !busy => {
                let done = match (request, value, data) {
                    (INSTALL, 0, []) => self.install(),
                    (FIRST, 0 | 1, []) => self.first(Part::SLOTS[value as usize]),
                    (BLANK_SETTINGS, 0, b"settings") => self.blank_settings(),
                    _ => return false,
                };
                self.outcome = done.err().unwrap_or(Outcome::Done);
                if self.writing.is_some() {
                    self.outcome = Outcome::None;
                }
                done.is_ok()
            }
            DISK if !busy && data.is_empty() => {
                self.disk = self.flash.has_stock_disk().then_some(value);
                self.disk.is_some()
            }
            0x10..=0x1F => self.load.take(request, value, data),
            _ => false,
        }
    }
    /// Where to go, if it is time. `quiet`: milliseconds since the last request
    pub fn leave(&self, quiet: u64) -> Option<Leave> {
        self.leave.filter(|_| quiet >= ANSWER_GONE)
    }
    /// Whether it is time for the stock firmware's disk
    pub fn to_disk(&self, quiet: u64) -> bool {
        let due = |s: u16| quiet >= (s as u64 * 1000).max(ANSWER_GONE);
        self.writing.is_none() && self.disk.is_some_and(due)
    }
    pub fn is_writing(&self) -> bool {
        self.writing.is_some()
    }

    fn status(&mut self) -> [u8; 64] {
        let flash: &dyn Flash = &self.flash;
        let (states, own) = *self.known.get_or_insert_with(|| {
            let state = |s| match versions::program(flash.contents(), s) {
                None => State::Empty,
                Some(_) if flash.is_whole(s) => State::Whole,
                Some(_) => State::Damaged,
            };
            (Part::SLOTS.map(state), versions::rescue(flash.contents()).is_some())
        });
        let mut a = [0; 64];
        let version = env!("CARGO_PKG_VERSION").as_bytes();
        a[..version.len()].copy_from_slice(version);
        a[16] = is_laid_out(flash.contents()) as u8;
        a[17] = own as u8;
        a[18] = self.writing.is_some() as u8;
        a[19] = self.outcome as u8;
        a[20..24].copy_from_slice(&(self.done as u32).to_le_bytes());
        a[24..28].copy_from_slice(&(self.length as u32).to_le_bytes());
        a[28..31].copy_from_slice(&self.chip);
        for ((slot, state), a) in Part::SLOTS.into_iter().zip(states).zip(a[32..].chunks_mut(16)) {
            a[0] = state as u8;
            if matches!(state, State::Damaged | State::Whole) {
                // Number, length and checksum, as in the record
                let record = &flash.part(slot)[..20];
                a[4..8].copy_from_slice(&record[4..8]);
                a[8..].copy_from_slice(&record[12..]);
            }
        }
        a
    }
    fn is_ours(&self) -> Result<(), Outcome> {
        match is_laid_out(self.flash.contents()) {
            true => Ok(()),
            false => Err(Outcome::NotOurs),
        }
    }
    fn install(&mut self) -> Result<(), Outcome> {
        self.is_ours()?;
        let file = self.load.store.image();
        let head = file.first_chunk::<HEADER>().ok_or(Outcome::NoFile)?;
        let header = Header::read(head, file.len() as u64).map_err(|r| match r {
            Refusal::Foreign => Outcome::Foreign,
            Refusal::Damaged => Outcome::Damaged,
        })?;
        if crc_of(&file[HEADER..]) != header.crc() {
            return Err(Outcome::Damaged);
        }
        let place = place_for_rescue(&self.flash).ok_or(Outcome::Failed)?;
        self.status();
        if let Some((states, _)) = &mut self.known {
            states[(place.0 != Part::First) as usize] = State::Changing;
        }
        (self.length, self.done) = (header.length(), 0);
        self.writing = Some(Writing::new(place, header));
        // The file must stay as it was checked
        self.load.locked = true;
        Ok(())
    }
    /// Goes on with the writing, by a sector: a tenth of a second at most. To be called again and again.
    pub fn step(&mut self) {
        let Some(mut w) = self.writing.take() else { return };
        let (at, wants) = (HEADER + w.done(), w.wants());
        let result = match wants {
            0 => w.finish(&mut self.flash).map(|_| None),
            _ => w
                .add(&mut self.flash, &self.load.store.image()[at..at + wants])
                .map(|_| Some(w)),
        };
        self.outcome = match result {
            Ok(Some(w)) => {
                self.done = w.done();
                self.writing = Some(w);
                return;
            }
            Ok(None) => Outcome::Done,
            Err(_) => Outcome::Failed,
        };
        self.load.locked = false;
        self.known = None;
    }
    fn first(&mut self, slot: Part) -> Result<(), Outcome> {
        self.is_ours()?;
        let flash: &dyn Flash = &self.flash;
        if !Part::SLOTS.iter().all(|s| flash.is_whole(*s)) {
            return Err(Outcome::NotBoth);
        }
        self.known = None;
        make_first(&mut self.flash, slot).map_err(|_| Outcome::Failed)
    }
    fn blank_settings(&mut self) -> Result<(), Outcome> {
        self.is_ours()?;
        for at in Part::Settings.range().step_by(SECTOR) {
            let at = at - Part::Settings.range().start;
            self.flash.erase(Part::Settings, at).map_err(|_| Outcome::Failed)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
