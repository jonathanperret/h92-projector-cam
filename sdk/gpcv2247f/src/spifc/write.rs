//! Erasing and programming, within a range that the caller names first.
//!
//! **These commands exist here and no others**: allow writing (`0x06`), erase one sector (`0x20`), program one page
//! (`0x02`). None may be added for the security registers, for the status registers, or for a whole block or chip.
//!
//! While the chip works it obeys nothing, and its window shows nothing: until it has finished, interrupts are off and
//! only code and data in the SDRAM are used.
use super::{Commands, Spifc, Then, DONE, LIMIT, READY};
use crate::regs::spifc::*;
use crate::time::{wait_until, Instant, Micros};
use crate::{cache, system, TimedOut};
use core::ops::Range;

/// What is erased at once.
pub const SECTOR: usize = 0x1000;
/// What is programmed at once.
pub const PAGE: usize = 0x100;

#[derive(Clone, Copy)]
#[repr(u8)]
enum Change {
    AllowWriting = 0x06,
    EraseSector = 0x20,
    ProgramPage = 0x02,
}
const STATUS_0: u8 = 0x05;
const STATUS_1: u8 = 0x35;
/// The chip is erasing or programming
const BUSY: u32 = 1;
/// Of the first status register: what the chip refuses to change, bits BP4 to BP0
const PROTECTED: u32 = 0x7C;
/// Of the second: CMP, which turns those round
const REVERSED: u32 = 1 << 6;
/// An erase takes 25 ms at most and a page 2.5 ms (data sheet); a chip that has aged gets more.
const WORK: Micros = Micros(400_000);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Another chip than the caller expects: its ID
    WrongChip([u8; 3]),
    /// The chip protects some of its contents: its two status registers
    Protected(u8, u8),
    /// Not within the range of the [`Writer`], or that range is not one of whole sectors of the chip. Nothing was sent.
    OutOfRange,
    /// This byte would need an erase first. Nothing of its page was changed.
    NotBlank(usize),
    /// Read back, this byte is not what it should be.
    Differs(usize),
    /// The controller or the chip does not finish. **The chip may still be busy**: then nothing can be read from the
    /// flash, and the next change waits for it first.
    TimedOut,
}
impl From<TimedOut> for Error {
    fn from(_: TimedOut) -> Error {
        Error::TimedOut
    }
}
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self {
            Error::WrongChip(id) => write!(f, "an unknown flash chip, {id:02x?}"),
            Error::Protected(a, b) => write!(f, "the flash is protected, {a:#04x} {b:#04x}"),
            Error::OutOfRange => write!(f, "outside the part of the flash that may change"),
            Error::NotBlank(at) => write!(f, "the flash is not blank at {at:#x}"),
            Error::Differs(at) => write!(f, "the flash does not keep its contents at {at:#x}"),
            Error::TimedOut => write!(f, "the flash chip does not answer in time"),
        }
    }
}

/// The right to change one range of the flash, from [`Spifc::writer`]. Addresses are those of the flash, from 0.
///
/// Each change is read back and compared. Interrupts are off for up to 25 ms while a sector is erased, and 2.5 ms while a
/// page is programmed: sound that plays has gaps.
pub struct Writer<'a> {
    spifc: &'a mut Spifc,
    range: Range<usize>,
    size: usize,
}

impl Spifc {
    /// Allows changes within `range`, whole sectors, and nowhere else. The chip must have this ID and size, and protect
    /// nothing.
    pub fn writer(&mut self, range: Range<usize>, id: [u8; 3], size: usize) -> Result<Writer<'_>, Error> {
        let whole = range.start.is_multiple_of(SECTOR) && range.end.is_multiple_of(SECTOR);
        if !whole || range.start >= range.end || range.end > size {
            return Err(Error::OutOfRange);
        }
        let found = self.id()?;
        if found != id {
            return Err(Error::WrongChip(found));
        }
        let (a, b) = critical_section::with(|_| {
            let mut commands = Commands::begin()?;
            commands.finished()?;
            Ok::<_, TimedOut>((commands.ask::<1>(STATUS_0)?[0], commands.ask::<1>(STATUS_1)?[0]))
        })?;
        if a & PROTECTED != 0 || b & REVERSED != 0 {
            return Err(Error::Protected(a as u8, b as u8));
        }
        Ok(Writer {
            spifc: self,
            range,
            size,
        })
    }
}

impl Commands {
    /// Waits until the chip has nothing to do.
    fn finished(&mut self) -> Result<(), TimedOut> {
        let start = Instant::now();
        while self.ask::<1>(STATUS_0)?[0] & BUSY != 0 {
            if start.elapsed() > WORK {
                return Err(TimedOut);
            }
        }
        Ok(())
    }
    fn change(&mut self, change: Change, then: Then) -> Result<(), TimedOut> {
        self.finished()?;
        self.send(Change::AllowWriting as u8, Then::Nothing)?;
        self.send(change as u8, then)
    }
}

impl Writer<'_> {
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }
    /// The whole flash, as memory.
    pub fn contents(&self) -> &[u8] {
        // SAFETY: `Spifc::writer` was told the size, and only `&mut self` changes anything
        unsafe { self.spifc.window(self.size) }
    }
    /// Whether everything in `range` is as after an erase.
    pub fn is_blank(&self, range: Range<usize>) -> Result<bool, Error> {
        let d = self.contents().get(range).ok_or(Error::OutOfRange)?;
        Ok(d.iter().all(|b| *b == 0xFF))
    }

    fn check(&self, at: usize, length: usize) -> Result<(), Error> {
        let end = at.checked_add(length).ok_or(Error::OutOfRange)?;
        if at < self.range.start || end > self.range.end {
            return Err(Error::OutOfRange);
        }
        Ok(())
    }

    /// Makes one sector blank, all bytes `0xFF`. `at` is its first byte.
    pub fn erase(&mut self, at: usize) -> Result<(), Error> {
        self.check(at, SECTOR)?;
        if !at.is_multiple_of(SECTOR) {
            return Err(Error::OutOfRange);
        }
        self.work(|commands| commands.change(Change::EraseSector, Then::Address(at as u32)))?;
        self.compare(at, &[0xFF; SECTOR])
    }

    /// Writes `data` from `at` on, any place and length, where the flash is blank: an app that programs what is not gets
    /// [`Error::NotBlank`]. Bytes around stay. After an error, the pages before the one that fails are written.
    pub fn program(&mut self, at: usize, data: &[u8]) -> Result<(), Error> {
        self.check(at, data.len())?;
        let mut done = 0;
        while done < data.len() {
            let (from, inside) = (at + done, (at + done) % PAGE);
            let count = (PAGE - inside).min(data.len() - done);
            // A whole page always, as was tried on the camera. A copy: `data` may be in the flash itself
            let mut page = [0; PAGE];
            page.copy_from_slice(&self.contents()[from - inside..][..PAGE]);
            let old = page;
            page[inside..inside + count].copy_from_slice(&data[done..done + count]);
            if let Some(i) = (0..PAGE).find(|i| page[*i] & !old[*i] != 0) {
                return Err(Error::NotBlank(from - inside + i));
            }
            if page != old {
                self.program_page(from - inside, &page)?;
            }
            done += count;
        }
        Ok(())
    }

    /// Puts `data` at `at`, whatever is there: erases the sectors that need it, and leaves alone those that hold the right
    /// bytes already. Bytes around stay, **but a power cut in the middle can lose the rest of a sector.**
    pub fn replace(&mut self, at: usize, data: &[u8]) -> Result<(), Error> {
        self.check(at, data.len())?;
        let mut done = 0;
        while done < data.len() {
            let (from, inside) = (at + done, (at + done) % SECTOR);
            let count = (SECTOR - inside).min(data.len() - done);
            let mut sector = [0; SECTOR];
            sector.copy_from_slice(&self.contents()[from - inside..][..SECTOR]);
            let old = sector;
            sector[inside..inside + count].copy_from_slice(&data[done..done + count]);
            if sector.iter().zip(&old).any(|(new, old)| new & !old != 0) {
                self.erase(from - inside)?;
            }
            self.program(from - inside, &sector)?;
            done += count;
        }
        Ok(())
    }

    fn program_page(&mut self, at: usize, page: &[u8; PAGE]) -> Result<(), Error> {
        self.work(|commands| {
            commands.change(Change::ProgramPage, Then::Data(at as u32, PAGE))?;
            for byte in page {
                R_SPIFC_TX_WD.write(*byte as u32);
                wait_until(LIMIT, || R_SPIFC_CTRL.read() & (READY | DONE) == READY | DONE)?;
                R_SPIFC_CTRL.set(DONE);
            }
            Ok(())
        })?;
        self.compare(at, page)
    }

    /// Has the chip do something, and waits for its end; then the window shows the new contents.
    fn work(&mut self, start: impl FnOnce(&mut Commands) -> Result<(), TimedOut>) -> Result<(), Error> {
        // The caller may have interrupts off all the time
        system::feed_watchdog();
        let result = critical_section::with(|_| {
            let mut commands = Commands::begin()?;
            start(&mut commands)?;
            commands.finished()
        });
        // Whether the cache holds what the window shows is not known
        cache::drain();
        cache::forget_all();
        Ok(result?)
    }
    fn compare(&self, at: usize, expected: &[u8]) -> Result<(), Error> {
        let found = &self.contents()[at..at + expected.len()];
        match found.iter().zip(expected).position(|(a, b)| a != b) {
            Some(i) => Err(Error::Differs(at + i)),
            None => Ok(()),
        }
    }
}
