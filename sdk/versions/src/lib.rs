//! How our firmware lies in the flash, the format of its updates, and the writing of a version. For the firmware itself and for the
//! rescue program: no allocator, and no driver. The user brings the flash ([`Flash`]).
//!
//! | Offset | |
//! |---|---|
//! | 0 | The header for the BootROM |
//! | `0x1000` | The first day of the clock |
//! | `0x100000`, `0x400000` | The two slots: a record, and at [`PROGRAM`] a program that starts at address 0 |
//! | `0x700000` | The [`settings`] |
//! | `0x7DC000` | The rescue program, with a record like those of the slots ([`RESCUE`]) |
//! | `0x7FC000` | The first stage |
//!
//! `../../image.py` lays it out. A record: a mark, a number, the program's offset in the flash, its length, its CRC-32, and the CRC-32
//! of these five words. The first stage (`../../boot`) starts the program with the highest number whose checksums are right.
#![no_std]
#[cfg(any(test, all(feature = "chip", not(target_os = "none"))))]
extern crate alloc;
use core::ops::Range;

#[cfg(any(test, all(feature = "chip", not(target_os = "none"))))]
pub mod chip;
pub mod settings;
#[cfg(test)]
mod tests;

/// Erased at once
pub const SECTOR: usize = 0x1000;
/// The whole flash
pub const SIZE: usize = 0x80_0000;
/// Of a slot; the program starts behind the record, at [`PROGRAM`]
pub const SLOT_SIZE: usize = 0x30_0000;
pub const PROGRAM: usize = 0x100;
const RECORD: usize = 24;
/// Where the rescue program is, with its record. **Nothing on the camera writes it.**
pub const RESCUE: Range<usize> = 0x7D_C000..STAGE;
/// The first stage: its sector, and what is in it (`../../boot/src/main.rs`)
const STAGE: usize = 0x7F_C000;
const STAGE_MARK: &[u8] = b"H92 first stage";

/// The parts that can be written. The rest cannot: header, first day of the clock, rescue program, first stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    First,
    Second,
    Settings,
}
impl Part {
    pub const SLOTS: [Part; 2] = [Part::First, Part::Second];
    pub const fn range(self) -> Range<usize> {
        let (start, size) = match self {
            Part::First => (0x10_0000, SLOT_SIZE),
            Part::Second => (0x40_0000, SLOT_SIZE),
            Part::Settings => (0x70_0000, 2 * SECTOR),
        };
        start..start + size
    }
}

/// Offsets are those within the part.
pub trait Flash {
    /// All of it, to read
    fn contents(&self) -> &[u8];
    /// The start of the program that runs, as far as it does not change itself. `None` if it did not come from a slot.
    fn running(&self) -> Option<&[u8]> {
        None
    }
    /// Called again and again while a slot is read, which can take a second: a place to feed a watchdog.
    fn reading(&self) {}
    /// Makes a sector blank. `Ok` here and below: it was read back.
    fn erase(&mut self, part: Part, at: usize) -> Result<(), Broken>;
    /// Writes where it is blank.
    fn program(&mut self, part: Part, at: usize, data: &[u8]) -> Result<(), Broken>;
}
impl dyn Flash + '_ {
    pub fn part(&self, part: Part) -> &[u8] {
        &self.contents()[part.range()]
    }
    pub fn is_ours(&self) -> bool {
        is_ours(self.contents())
    }
    /// [`is_whole`]
    pub fn is_whole(&self, slot: Part) -> bool {
        is_whole_with(self.contents(), slot, || self.reading())
    }
}
/// The flash or the source did not do what it should, or the flash is not ours to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Broken;

/// Whether the flash has a header that starts our first stage, and that stage. **Where it has not, nothing may be written:** a
/// program that runs from RAM may find the stock firmware there.
pub fn is_laid_out(flash: &[u8]) -> bool {
    const MAGIC: u32 = u32::from_le_bytes(*b"SPII");
    const SOURCE: u32 = 0x3000_0000 + STAGE as u32;
    flash.len() == SIZE
        && (word(flash, 0), word(flash, 4), word(flash, 20)) == (MAGIC, SOURCE, MAGIC ^ SOURCE)
        && flash[STAGE..][..SECTOR]
            .windows(STAGE_MARK.len())
            .any(|w| w == STAGE_MARK)
}
/// The same, with a version of our firmware: what that firmware itself asks before it writes.
pub fn is_ours(flash: &[u8]) -> bool {
    is_laid_out(flash) && Part::SLOTS.iter().any(|s| program(flash, *s).is_some())
}

/// Number and program of a record with this mark, if it is right. The program may be damaged.
fn recorded<'a>(flash: &'a [u8], place: Range<usize>, mark: &[u8; 4]) -> Option<(u32, &'a [u8])> {
    let d = flash.get(place.clone())?;
    let whole = &d[..4] == mark && Crc::of(&d[..RECORD - 4]) == word(d, RECORD - 4);
    let here = word(d, 8) as usize == place.start + PROGRAM;
    let program = d[PROGRAM..].get(..word(d, 12) as usize)?;
    (whole && here).then_some((word(d, 4), program))
}
/// The number of the program in a slot, and the program, if the first stage would take the record. The program may be damaged:
/// [`is_whole`].
pub fn program(flash: &[u8], slot: Part) -> Option<(u32, &[u8])> {
    recorded(flash, slot.range(), b"H92F")
}
/// Whether the first stage would start what is in this slot. Reads all of it.
pub fn is_whole(flash: &[u8], slot: Part) -> bool {
    is_whole_with(flash, slot, || {})
}
fn is_whole_with(flash: &[u8], slot: Part, reading: impl Fn()) -> bool {
    let crc = word(flash, slot.range().start + 16);
    program(flash, slot).is_some_and(|(_, d)| Crc::of_with(d, reading) == crc)
}
/// The rescue program, if it is whole. It starts at address 0.
pub fn rescue(flash: &[u8]) -> Option<&[u8]> {
    let crc = word(flash, RESCUE.start + 16);
    let (_, d) = recorded(flash, RESCUE, b"H92R")?;
    (Crc::of(d) == crc).then_some(d)
}

/// CRC-32 as of zlib
#[derive(Clone, Copy)]
pub struct Crc(u32);
static CRC: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let (mut c, mut bit) = (i as u32, 0);
        while bit < 8 {
            c = c >> 1 ^ if c & 1 == 1 { 0xEDB8_8320 } else { 0 };
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};
impl Crc {
    pub fn new() -> Crc {
        Crc(!0)
    }
    pub fn add(&mut self, data: &[u8]) {
        for b in data {
            self.0 = self.0 >> 8 ^ CRC[(self.0 as u8 ^ b) as usize];
        }
    }
    pub fn value(self) -> u32 {
        !self.0
    }
    pub fn of(data: &[u8]) -> u32 {
        Crc::of_with(data, || {})
    }
    /// `reading` is called after each 64 KiB at least.
    fn of_with(data: &[u8], reading: impl Fn()) -> u32 {
        let mut crc = Crc::new();
        for part in data.chunks(0x1_0000) {
            crc.add(part);
            reading();
        }
        crc.value()
    }
}
impl Default for Crc {
    fn default() -> Self {
        Crc::new()
    }
}

/// The word at this place, 0 behind the end
pub fn word(d: &[u8], at: usize) -> u32 {
    d.get(at..)
        .and_then(|d| d.first_chunk())
        .map_or(0, |b| u32::from_le_bytes(*b))
}

/// Before the program, in the file of an update (`image.py update`)
pub const HEADER: usize = 64;
const FORMAT: u32 = 1;
const CAMERA: [u8; 8] = *b"H92\0\0\0\0\0";

/// The text of a version: up to the first 0
pub fn text(version: &[u8; 16]) -> &str {
    let end = version.iter().position(|b| *b == 0).unwrap_or(version.len());
    core::str::from_utf8(&version[..end]).unwrap_or("")
}

/// The start of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    version: [u8; 16],
    length: usize,
    crc: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Something else, or for another camera
    Foreign,
    Damaged,
}
impl Header {
    /// `size`: of the whole file
    pub fn read(d: &[u8; HEADER], size: u64) -> Result<Header, Refusal> {
        if &d[..4] != b"H92U" {
            return Err(Refusal::Foreign);
        }
        if Crc::of(&d[..HEADER - 4]) != word(d, HEADER - 4) {
            return Err(Refusal::Damaged);
        }
        if word(d, 4) != FORMAT || d[8..16] != CAMERA {
            return Err(Refusal::Foreign);
        }
        let h = Header {
            version: *d[16..].first_chunk().ok_or(Refusal::Damaged)?,
            length: word(d, 32) as usize,
            crc: word(d, 36),
        };
        let fits = h.length.is_multiple_of(4) && (4..=SLOT_SIZE - PROGRAM).contains(&h.length);
        match fits && size == (HEADER + h.length) as u64 {
            true => Ok(h),
            false => Err(Refusal::Damaged),
        }
    }
    pub fn version(&self) -> &str {
        text(&self.version)
    }
    pub fn length(&self) -> usize {
        self.length
    }
    pub fn crc(&self) -> u32 {
        self.crc
    }
}

fn record(number: u32, slot: Part, h: &Header) -> [u8; RECORD] {
    let mut r = [0; RECORD];
    let source = slot.range().start + PROGRAM;
    let words = [
        u32::from_le_bytes(*b"H92F"),
        number,
        source as u32,
        h.length as u32,
        h.crc,
    ];
    for (to, w) in r.chunks_mut(4).zip(words) {
        to.copy_from_slice(&w.to_le_bytes());
    }
    let crc = Crc::of(&r[..RECORD - 4]);
    r[RECORD - 4..].copy_from_slice(&crc.to_le_bytes());
    r
}

/// Where a new version goes, and its number: the slot that does not run. `None` if what runs is in neither: then nothing may be
/// written.
pub fn place(flash: &dyn Flash) -> Option<(Part, u32)> {
    let running = flash.running().filter(|_| flash.is_ours())?;
    let programs = Part::SLOTS.map(|s| program(flash.contents(), s));
    let runs = programs.map(|p| p.is_some_and(|(_, d)| d.starts_with(running)));
    let numbers = programs.map(|p| p.map_or(0, |(n, _)| n));
    let slot = match runs {
        [false, false] => return None,
        [true, false] => Part::Second,
        [false, true] => Part::First,
        // The same in both: the older one goes
        [true, true] if numbers[0] < numbers[1] => Part::First,
        [true, true] => Part::Second,
    };
    Some((slot, numbers[0].max(numbers[1]).checked_add(1)?))
}

/// The same for the rescue program, beside which no version runs: a slot that is not whole, else the older one. Reads both slots.
/// `None` if the flash is not laid out for our firmware: nothing may be written.
pub fn place_for_rescue(flash: &dyn Flash) -> Option<(Part, u32)> {
    let d = flash.contents();
    if !is_laid_out(d) {
        return None;
    }
    let numbers = Part::SLOTS.map(|s| program(d, s).map_or(0, |(n, _)| n));
    let slot = match Part::SLOTS.map(|s| flash.is_whole(s)) {
        [false, _] => Part::First,
        [true, false] => Part::Second,
        [true, true] if numbers[0] < numbers[1] => Part::First,
        [true, true] => Part::Second,
    };
    Some((slot, numbers[0].max(numbers[1]).checked_add(1)?))
}

/// Makes the version in this slot the one that starts, by a new number. Only if both versions are whole: should the power fail,
/// the other one starts. Nothing is written if it is the one that starts already.
pub fn make_first(flash: &mut dyn Flash, slot: Part) -> Result<(), Broken> {
    let d = flash.contents();
    if !is_laid_out(d) || !Part::SLOTS.iter().all(|s| flash.is_whole(*s)) {
        return Err(Broken);
    }
    let [a, b] = Part::SLOTS.map(|s| program(d, s).map_or(0, |(n, _)| n));
    let (own, other) = if slot == Part::First { (a, b) } else { (b, a) };
    if own > other {
        return Ok(());
    }
    let old = &d[slot.range()];
    let header = Header {
        version: [0; 16],
        length: word(old, 12) as usize,
        crc: word(old, 16),
    };
    let new = record(other.checked_add(1).ok_or(Broken)?, slot, &header);
    let mut sector = [0; SECTOR];
    sector.copy_from_slice(&old[..SECTOR]);
    flash.erase(slot, 0)?;
    flash.program(slot, PROGRAM, &sector[PROGRAM..])?;
    flash.program(slot, 0, &new)
}

/// The writing of a version, a sector at a time, in an order that lets the camera start at every moment: the slot's old record goes
/// first, the program follows, and once all of it was read back comes its record. After an error, or if the power fails, the slot
/// has no valid record, and the other version starts.
///
/// ```ignore
/// let mut w = Writing::new(place(flash)?, header);
/// while w.wants() > 0 {
///     w.add(flash, the_next_bytes_of_the_program(w.wants()))?;
/// }
/// w.finish(flash)?;
/// ```
pub struct Writing {
    slot: Part,
    number: u32,
    header: Header,
    done: usize,
}
impl Writing {
    /// `place` comes from [`place`] or [`place_for_rescue`], for this flash as it is now. Nothing is written yet.
    pub fn new(place: (Part, u32), header: Header) -> Writing {
        Writing {
            slot: place.0,
            number: place.1,
            header,
            done: 0,
        }
    }
    /// Bytes of the program that are in the flash
    pub fn done(&self) -> usize {
        self.done
    }
    /// How many bytes the next [`Writing::add`] takes, [`SECTOR`] at most. 0: all are there.
    pub fn wants(&self) -> usize {
        let at = PROGRAM + self.done;
        (self.header.length - self.done).min(SECTOR - at % SECTOR)
    }
    /// The next part of the program, exactly as much as [`Writing::wants`] says.
    pub fn add(&mut self, flash: &mut dyn Flash, data: &[u8]) -> Result<(), Broken> {
        if data.len() != self.wants() || data.is_empty() || !is_laid_out(flash.contents()) {
            return Err(Broken);
        }
        let at = PROGRAM + self.done;
        // The first sector has the old record: that goes before anything else
        flash.erase(self.slot, at / SECTOR * SECTOR)?;
        flash.program(self.slot, at, data)?;
        self.done += data.len();
        Ok(())
    }
    /// Compares the checksum of the program in the flash, and makes it the one that starts.
    pub fn finish(self, flash: &mut dyn Flash) -> Result<(), Broken> {
        let program = &flash.part(self.slot)[PROGRAM..][..self.done];
        if self.done != self.header.length || Crc::of_with(program, || flash.reading()) != self.header.crc {
            return Err(Broken);
        }
        flash.program(self.slot, 0, &record(self.number, self.slot, &self.header))
    }
}
