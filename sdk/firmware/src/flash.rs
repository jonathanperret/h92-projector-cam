//! What our firmware uses of the flash: two slots for its versions, and a place for the settings. `../../image.py` lays it out.
use core::ops::Range;

/// Erased at once
pub const SECTOR: usize = 0x1000;
/// Of a slot; the program starts behind the record, at [`PROGRAM`]
pub const SLOT_SIZE: usize = 0x30_0000;
pub const PROGRAM: usize = 0x100;
pub(crate) const RECORD: usize = 24;
/// The first stage: its sector, and what is in it (`../../boot/src/main.rs`)
const STAGE: usize = 0x7F_C000;
const STAGE_MARK: &[u8] = b"H92 first stage";

/// The parts that can be written. The rest cannot: header, clock settings, first stage.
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
    /// The start of the program that runs, as far as it does not change itself. `None` if it did not come from the flash.
    fn running(&self) -> Option<&[u8]>;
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
}
/// The flash or the card did not do what it should, or the flash is not ours to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Broken;

/// Whether the flash is laid out for our firmware: a header that starts our first stage, that stage, and a version of ours. **Where
/// it is not, nothing may be written:** a program that runs from RAM may find the stock firmware there.
pub fn is_ours(flash: &[u8]) -> bool {
    const MAGIC: u32 = u32::from_le_bytes(*b"SPII");
    const SOURCE: u32 = 0x3000_0000 + STAGE as u32;
    let header = (word(flash, 0), word(flash, 4), word(flash, 20)) == (MAGIC, SOURCE, MAGIC ^ SOURCE);
    header
        && flash[STAGE..][..SECTOR]
            .windows(STAGE_MARK.len())
            .any(|w| w == STAGE_MARK)
        && Part::SLOTS.iter().any(|s| program(flash, *s).is_some())
}

/// The number of the program in a slot, and the program, if the first stage would take the record. The program may be damaged.
pub fn program(flash: &[u8], slot: Part) -> Option<(u32, &[u8])> {
    let d = &flash[slot.range()];
    let whole = &d[..4] == b"H92F" && Crc::of(&d[..RECORD - 4]) == word(d, RECORD - 4);
    let here = word(d, 8) as usize == slot.range().start + PROGRAM;
    let program = d.get(PROGRAM..)?.get(..word(d, 12) as usize)?;
    (whole && here).then_some((word(d, 4), program))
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
        let mut crc = Crc::new();
        crc.add(data);
        crc.value()
    }
}
impl Default for Crc {
    fn default() -> Self {
        Crc::new()
    }
}

pub(crate) fn word(d: &[u8], at: usize) -> u32 {
    d[at..].first_chunk().map_or(0, |b| u32::from_le_bytes(*b))
}
