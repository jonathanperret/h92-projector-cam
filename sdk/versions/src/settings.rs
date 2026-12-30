//! Where the settings are kept: two sectors of the flash, written in turn. If the power fails, those from before are still there.
//!
//! | Offset | |
//! |---|---|
//! | 0 | `H92S` |
//! | 4 | Number: the higher one counts |
//! | 8 | Length of the text |
//! | 12 | The text, a line `name=value` for each setting |
//! | behind it | CRC-32 of all before |
//!
//! The firmware writes them (`../../firmware/src/store.rs`); the apps that it starts read them too.
use crate::{is_ours, word, Crc, Part, SECTOR};

pub const MARK: &[u8] = b"H92S";
pub const TEXT: usize = 12;

/// The sector's number and text, if it is whole.
pub fn read(d: &[u8]) -> Option<(u32, &[u8])> {
    let end = TEXT.checked_add(word(d, 8) as usize).filter(|e| *e <= SECTOR - 4)?;
    let whole = d.get(..4)? == MARK && Crc::of(d.get(..end)?) == word(d, end);
    whole.then(|| (word(d, 4), &d[TEXT..end]))
}
/// Both sectors, of the whole flash.
pub fn both(flash: &[u8]) -> [Option<(u32, &[u8])>; 2] {
    let range = Part::Settings.range();
    [0, SECTOR].map(|at| read(flash.get(range.start + at..range.end)?))
}
/// The text that counts. `None` if there is none, or if the flash is not ours.
pub fn newest(flash: &[u8]) -> Option<&[u8]> {
    let last = both(flash).into_iter().flatten().max_by_key(|r| r.0)?;
    // Last, as it reads the most
    is_ours(flash).then_some(last.1)
}
