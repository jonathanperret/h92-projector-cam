//! The memory card (`camera/board.md`, Pins; `soc/sd.md`), and the files on it: FAT16 and FAT32, FAT12 and exFAT too,
//! with long names.
//!
//! ```ignore
//! let fs = h.card.mount()?;
//! let level = fs.read("GAMES/level 1.bin")?;
//! fs.write("GAMES/score.txt", b"1200")?;
//! for entry in fs.list("GAMES")? { println!("{} {}", entry.name, entry.size) }
//! ```
//!
//! Paths start at the root folder, with or without a `/`; small and capital letters are the same. **What a function of
//! [`Fs`] writes is on the card when it returns.** What is written to an open [`File`] is there after
//! [`File::flush`] or [`File::close`]; dropping the file closes it too, but does not tell errors.
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use fat::{Disk, DiskError, Entry as Record, FileId, Volume};
use gpcv2247f::sdc::{Sdc, Wires};
use gpcv2247f::{dma, gpio, peripherals};

pub use fat::{Mode, Time};
pub use gpcv2247f::sdc::{Card as CardInfo, Error as BlockError, BLOCK};

/// What can go wrong. As a text (`{}`) it says what to do, in a few words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// No card in the slot, or it was taken out; [`Card::mount`] again
    NoCard,
    /// The card answers, but not as an SD card must, or its data come damaged
    CardFails,
    /// No FAT or exFAT on the card
    NoFileSystem,
    /// What the card says of its files makes no sense
    Damaged,
    NotFound,
    /// The name is taken
    Exists,
    /// Characters or a length that names cannot have
    BadName,
    /// A folder where a file was expected, one that is not empty, or a file marked read only
    Denied,
    Full,
    /// Already open: a file is open for reading any number of times, or once for writing
    InUse,
    /// More than 8 files open
    TooManyOpen,
    /// Not enough free memory in the camera for the whole file
    NoMemory,
}

impl From<fat::Error> for Error {
    fn from(e: fat::Error) -> Error {
        use fat::Error as F;
        match e {
            F::NoCard | F::Closed => Error::NoCard,
            F::Io | F::WriteProtected => Error::CardFails,
            F::NoFilesystem => Error::NoFileSystem,
            F::Damaged => Error::Damaged,
            F::NotFound => Error::NotFound,
            F::Exists => Error::Exists,
            F::BadName => Error::BadName,
            F::Denied => Error::Denied,
            F::Full => Error::Full,
            F::Locked => Error::InUse,
            F::TooMany => Error::TooManyOpen,
        }
    }
}
impl From<BlockError> for Error {
    fn from(e: BlockError) -> Error {
        match e {
            BlockError::NoCard | BlockError::Gone => Error::NoCard,
            _ => Error::CardFails,
        }
    }
}
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.write_str(match self {
            Error::NoCard => "no memory card",
            Error::CardFails => "the memory card fails",
            Error::NoFileSystem => "the card is not formatted as FAT32",
            Error::Damaged => "the card's files are damaged: repair it on a computer",
            Error::NotFound => "not found on the card",
            Error::Exists => "the name is taken",
            Error::BadName => "not a possible name",
            Error::Denied => "not allowed for this file or folder",
            Error::Full => "the card is full",
            Error::InUse => "the file is in use",
            Error::TooManyOpen => "too many open files",
            Error::NoMemory => "the file is too large for the camera's memory",
        })
    }
}

/// The card as the file system sees it.
struct Blocks(Rc<RefCell<Sdc>>);

fn done(r: Result<(), BlockError>) -> Result<(), DiskError> {
    r.map_err(|e| match e {
        BlockError::NoCard | BlockError::Gone => DiskError::Gone,
        _ => DiskError::Failed,
    })
}
impl Disk for Blocks {
    fn sectors(&self) -> u32 {
        self.0.borrow().card().map_or(0, |c| c.blocks)
    }
    fn read(&mut self, sector: u32, to: &mut [u8]) -> Result<(), DiskError> {
        done(self.0.borrow_mut().read(sector, to))
    }
    fn write(&mut self, sector: u32, from: &[u8]) -> Result<(), DiskError> {
        done(self.0.borrow_mut().write(sector, from))
    }
    /// `write` returns when the card is done.
    fn sync(&mut self) -> Result<(), DiskError> {
        Ok(())
    }
}

/// With 24 KiB of buffers for folders and pieces of blocks
type Mounted = Volume<Blocks, 6, 8>;

/// The slot, and the card in it.
pub struct Card {
    sdc: Rc<RefCell<Sdc>>,
    fs: Option<Fs>,
}

impl Card {
    pub(crate) fn new(token: peripherals::Sdc0, dma: dma::Channel, pins: &peripherals::Pins) -> Card {
        // SAFETY: the board's pins of the card, which nothing else uses
        unsafe {
            pins.peripheral(gpio::number('D', 10), false);
            pins.peripheral(gpio::number('D', 11), true);
            pins.peripheral(gpio::number('D', 13), false);
        }
        Card {
            // One data wire, as the stock firmware: that the board has the others is not known
            sdc: Rc::new(RefCell::new(Sdc::new(token, dma, Wires::One))),
            fs: None,
        }
    }

    /// The files of the card in the slot. Call it again at any time: with the same card still there it returns at once,
    /// and open files stay open; with another card the files of the old one are closed.
    pub fn mount(&mut self) -> Result<Fs, Error> {
        let same = self.sdc.borrow_mut().present();
        if let Some(fs) = self.fs.as_ref().filter(|_| same) {
            return Ok(fs.clone());
        }
        self.start()?;
        let fs = self.fs.take().unwrap_or_else(|| Fs {
            volume: Rc::new(RefCell::new(Volume::new(Blocks(self.sdc.clone())))),
        });
        fs.volume.borrow_mut().mount()?;
        self.fs = Some(fs.clone());
        Ok(fs)
    }
    /// Makes the card empty: one partition with FAT32, or FAT16 or FAT12 up to 2 GB. **All that it holds is lost**, whatever
    /// that was; files that are open are closed. If it fails under way, the card has no file system until the next try.
    pub fn format(&mut self) -> Result<Fs, Error> {
        self.start()?;
        match self.fs.take() {
            Some(fs) => fs.volume.borrow_mut().format()?,
            None => Mounted::new(Blocks(self.sdc.clone())).format()?,
        }
        self.mount()
    }
    /// Whether the card of the last [`Card::mount`] or [`Card::start`] is still in the slot. Asks it: fast enough for
    /// every picture.
    pub fn is_present(&mut self) -> bool {
        self.sdc.borrow_mut().present()
    }
    /// Finds the card and makes it ready for [`Card::read_blocks`]; at once if it is still the one of before.
    pub fn start(&mut self) -> Result<CardInfo, BlockError> {
        let mut sdc = self.sdc.borrow_mut();
        if sdc.present() {
            if let Some(card) = sdc.card() {
                return Ok(card);
            }
        }
        sdc.start()
    }
    /// Reads whole blocks of 512 bytes, without the file system.
    pub fn read_blocks(&mut self, block: u32, to: &mut [u8]) -> Result<(), BlockError> {
        self.sdc.borrow_mut().read(block, to)
    }
    /// Writes whole blocks of 512 bytes, past the file system: **this can destroy what the card holds.** The next
    /// [`Card::mount`] reads the card's folders afresh.
    pub fn write_blocks(&mut self, block: u32, from: &[u8]) -> Result<(), BlockError> {
        self.fs = None;
        self.sdc.borrow_mut().write(block, from)
    }
}

/// A file or a folder in a list.
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    /// In bytes; 0 for a folder
    pub size: u64,
    pub is_folder: bool,
    pub is_hidden: bool,
    pub modified: Time,
}
impl Entry {
    fn new(r: &Record) -> Entry {
        Entry {
            name: r.name().collect(),
            size: r.size(),
            is_folder: r.is_dir(),
            is_hidden: r.is_hidden(),
            modified: r.modified(),
        }
    }
}

/// The files of a card. A handle: cloning it costs nothing.
#[derive(Clone)]
pub struct Fs {
    volume: Rc<RefCell<Mounted>>,
}

fn absolute(path: &str) -> String {
    let mut p = String::from("/");
    p.push_str(path.trim_matches('/'));
    p
}

impl Fs {
    /// A whole file.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, Error> {
        let mut file = self.open(path)?;
        let size = usize::try_from(file.size()).map_err(|_| Error::NoMemory)?;
        let mut data = Vec::new();
        data.try_reserve_exact(size).map_err(|_| Error::NoMemory)?;
        data.resize(size, 0);
        let n = file.read(&mut data)?;
        data.truncate(n);
        Ok(data)
    }
    pub fn read_to_string(&self, path: &str) -> Result<String, Error> {
        Ok(String::from_utf8_lossy(&self.read(path)?).into_owned())
    }
    /// Makes the file, or replaces what is in it.
    pub fn write(&self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.put(path, Mode::Replace, data)
    }
    /// Adds to the end of the file; makes it if needed.
    pub fn append(&self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.put(path, Mode::Append, data)
    }
    fn put(&self, path: &str, mode: Mode, data: &[u8]) -> Result<(), Error> {
        let mut file = self.open_with(path, mode)?;
        file.write(data)?;
        file.close()
    }

    /// Opens a file for reading, piece by piece.
    pub fn open(&self, path: &str) -> Result<File, Error> {
        self.open_with(path, Mode::Read)
    }
    /// Makes a file for writing piece by piece, or empties the one there is.
    pub fn create(&self, path: &str) -> Result<File, Error> {
        self.open_with(path, Mode::Replace)
    }
    pub fn open_with(&self, path: &str, mode: Mode) -> Result<File, Error> {
        let id = self.volume.borrow_mut().open(&absolute(path), mode)?;
        Ok(File {
            volume: self.volume.clone(),
            id,
        })
    }

    /// What a folder holds, in the card's order. `""` is the root folder.
    pub fn list(&self, folder: &str) -> Result<Vec<Entry>, Error> {
        let mut volume = self.volume.borrow_mut();
        let mut listing = volume.list(&absolute(folder))?;
        let (mut record, mut all) = (Record::EMPTY, Vec::new());
        while volume.next(&mut listing, &mut record)? {
            all.push(Entry::new(&record));
        }
        Ok(all)
    }
    /// What is under this path.
    pub fn entry(&self, path: &str) -> Result<Entry, Error> {
        let mut record = Record::EMPTY;
        self.volume.borrow_mut().stat(&absolute(path), &mut record)?;
        Ok(Entry::new(&record))
    }
    pub fn exists(&self, path: &str) -> bool {
        self.entry(path).is_ok()
    }
    /// Makes a folder. The one around it must be there.
    pub fn create_folder(&self, path: &str) -> Result<(), Error> {
        Ok(self.volume.borrow_mut().create_dir(&absolute(path))?)
    }
    /// Deletes a file, or an empty folder.
    pub fn delete(&self, path: &str) -> Result<(), Error> {
        Ok(self.volume.borrow_mut().remove(&absolute(path))?)
    }
    /// Gives a file or folder another name, also in another folder.
    pub fn rename(&self, from: &str, to: &str) -> Result<(), Error> {
        Ok(self.volume.borrow_mut().rename(&absolute(from), &absolute(to))?)
    }
    /// Writes what open files still have in memory.
    pub fn flush(&self) -> Result<(), Error> {
        Ok(self.volume.borrow_mut().flush()?)
    }
    /// Free bytes. On some cards the first call reads the whole table of the files, which takes seconds.
    pub fn free(&self) -> Result<u64, Error> {
        Ok(self.volume.borrow_mut().free_bytes()?)
    }
    /// Where the date of new files comes from; 2026-01-01 without.
    pub fn set_clock(&self, clock: fn() -> Time) {
        self.volume.borrow_mut().set_clock(clock)
    }
}

/// An open file, read and written from a position that moves on. Large pieces from a position that 512 divides are the
/// fastest: they go straight between the card and the buffer.
pub struct File {
    volume: Rc<RefCell<Mounted>>,
    id: FileId,
}

impl File {
    /// Reads until `to` is full or the file ends; how many bytes.
    pub fn read(&mut self, to: &mut [u8]) -> Result<usize, Error> {
        Ok(self.volume.borrow_mut().read(self.id, to)?)
    }
    /// Writes all of `from`. Pieces of blocks wait in memory until [`File::flush`] or [`File::close`].
    pub fn write(&mut self, from: &[u8]) -> Result<(), Error> {
        Ok(self.volume.borrow_mut().write(self.id, from)?)
    }
    /// Goes to this byte. Beyond the end, a file open for writing grows, by bytes that can be anything.
    pub fn seek(&mut self, to: u64) -> Result<(), Error> {
        Ok(self.volume.borrow_mut().seek(self.id, to)?)
    }
    pub fn position(&self) -> u64 {
        self.volume.borrow().position(self.id)
    }
    pub fn size(&self) -> u64 {
        self.volume.borrow().len(self.id)
    }
    /// Cuts the file at the present position.
    pub fn truncate(&mut self) -> Result<(), Error> {
        Ok(self.volume.borrow_mut().truncate(self.id)?)
    }
    /// All that was written is on the card when this returns.
    pub fn flush(&mut self) -> Result<(), Error> {
        Ok(self.volume.borrow_mut().sync(self.id)?)
    }
    /// Flushes and closes.
    pub fn close(self) -> Result<(), Error> {
        Ok(self.volume.borrow_mut().close(self.id)?)
    }
}
impl core::fmt::Write for File {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.write(s.as_bytes()).map_err(|_| core::fmt::Error)
    }
}
impl Drop for File {
    fn drop(&mut self) {
        // After `close` this finds the file closed
        let _ = self.volume.borrow_mut().close(self.id);
    }
}
