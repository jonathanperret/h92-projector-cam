//! A new version of this firmware, from the card into the flash. `image.py update` makes the file.
//!
//! The flash has two slots, each with a record and a program; the first stage (`../../boot`) starts the program with the highest
//! number whose checksums are right. The new one goes to the slot that does not run, in an order that lets the camera start
//! at every moment: the old record goes first, the program follows and is read back, and only then comes its record.
use crate::board::{Board, Reading};
use crate::flash::{program, word, Broken, Crc, Flash, Part, PROGRAM, RECORD, SECTOR, SLOT_SIZE};
use alloc::vec;

pub const FILE: &str = "SYSTEM/H92.UPD";
/// Before the program, in the file
pub const HEADER: usize = 64;
const FORMAT: u32 = 1;
const CAMERA: [u8; 8] = *b"H92\0\0\0\0\0";

/// Of this program. `image.py` reads it by its name in the ELF file's table of symbols, and puts it in the file.
#[no_mangle]
pub static VERSION: [u8; 16] = {
    let (mut v, text) = ([0; 16], env!("CARGO_PKG_VERSION").as_bytes());
    let mut i = 0;
    while i < text.len() {
        v[i] = text[i];
        i += 1;
    }
    v
};
/// The version of this program
pub fn version() -> &'static str {
    text(&VERSION)
}
fn text(version: &[u8; 16]) -> &str {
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

pub fn record(number: u32, slot: Part, h: &Header) -> [u8; RECORD] {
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

/// Where a new version goes, and its number. `None` if what runs is in neither slot: then nothing may be written.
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

/// Writes the file's program. `on_the_way` is told how many bytes are done, now and then. After an error, or if the power fails
/// at any moment, the slot has no valid record or a program that the checksum finds out, and the other version starts.
pub fn install(
    file: &mut dyn Reading,
    h: &Header,
    board: &mut dyn Board,
    on_the_way: &mut dyn FnMut(&mut dyn Board, usize),
) -> Result<(), Broken> {
    let (slot, number) = place(board.flash()).ok_or(Broken)?;
    let end = PROGRAM + h.length;
    let mut sector = vec![0; SECTOR];
    for at in (0..end).step_by(SECTOR) {
        // The first one has the record: that goes before anything else
        board.flash().erase(slot, at)?;
        let part = at.max(PROGRAM)..end.min(at + SECTOR);
        let data = &mut sector[..part.len()];
        file.read_at((HEADER + part.start - PROGRAM) as u64, data)
            .map_err(|_| Broken)?;
        board.flash().program(slot, part.start, data)?;
        on_the_way(board, part.end - PROGRAM);
    }
    let flash = board.flash();
    if Crc::of(&flash.part(slot)[PROGRAM..end]) != h.crc {
        return Err(Broken);
    }
    flash.program(slot, 0, &record(number, slot, h))
}

#[cfg(test)]
pub mod tests;
