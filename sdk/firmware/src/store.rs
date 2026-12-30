//! Where the settings are kept: two sectors of the flash, written in turn. If the power fails, those from before are still there.
//!
//! | Offset | |
//! |---|---|
//! | 0 | `H92S` |
//! | 4 | Number: the higher one counts |
//! | 8 | Length of the text |
//! | 12 | The text of [`Settings::to_file`] |
//! | behind it | CRC-32 of all before |
use crate::flash::{word, Broken, Crc, Flash, Part, SECTOR};
use crate::settings::Settings;
use alloc::vec::Vec;

const MARK: &[u8] = b"H92S";
const TEXT: usize = 12;

/// The sector's number and text, if it is whole.
fn read(d: &[u8]) -> Option<(u32, &[u8])> {
    let end = TEXT.checked_add(word(d, 8) as usize).filter(|e| *e <= SECTOR - 4)?;
    let whole = &d[..4] == MARK && Crc::of(&d[..end]) == word(d, end);
    whole.then(|| (word(d, 4), &d[TEXT..end]))
}
fn both(flash: &dyn Flash) -> [Option<(u32, &[u8])>; 2] {
    let (a, b) = flash.part(Part::Settings).split_at(SECTOR);
    [read(a), read(b)]
}

/// The defaults if there are none, or if the flash is not ours.
pub fn load(flash: &dyn Flash) -> Settings {
    if !flash.is_ours() {
        return Settings::default();
    }
    let last = both(flash).into_iter().flatten().max_by_key(|r| r.0);
    last.map(|r| Settings::from_file(r.1)).unwrap_or_default()
}

/// Writes them, if the flash is ours. It lasts some 0.02 s.
pub fn save(flash: &mut dyn Flash, settings: &Settings) -> Result<(), Broken> {
    if !flash.is_ours() {
        return Err(Broken);
    }
    let numbers = both(flash).map(|r| r.map(|r| r.0));
    let number = numbers.iter().flatten().max().map_or(Some(1), |n| n.checked_add(1));
    let sector = if numbers[0] <= numbers[1] { 0 } else { SECTOR };
    let text = settings.to_file();
    let mut d = Vec::with_capacity(TEXT + text.len() + 4);
    d.extend(MARK);
    d.extend(number.ok_or(Broken)?.to_le_bytes());
    d.extend((text.len() as u32).to_le_bytes());
    d.extend(text.as_bytes());
    d.extend(Crc::of(&d).to_le_bytes());
    flash.erase(Part::Settings, sector)?;
    flash.program(Part::Settings, sector, &d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Item;
    use crate::update::tests::{some, Chip};

    fn ours() -> Chip {
        let mut c = Chip::blank();
        c.lay_out();
        c.put(Part::First, 1, &some(1));
        c
    }
    fn volume(n: u8) -> Settings {
        let mut s = Settings::default();
        s.set(Item::Volume, n);
        s
    }

    #[test]
    fn in_turn() {
        let mut c = ours();
        assert_eq!(load(&c), Settings::default());
        for n in [1, 2, 3, 9, 0] {
            save(&mut c, &volume(n)).unwrap();
            assert_eq!(load(&c), volume(n));
        }
        // The one before is still there
        let sector = |c: &Chip, n: usize| Settings::from_file(read(&c.data[0x70_0000 + n * SECTOR..]).unwrap().1);
        assert_eq!((sector(&c, 0), sector(&c, 1)), (volume(0), volume(9)));
    }
    #[test]
    fn a_power_cut() {
        for cut in 0..2 {
            for before in 1..4 {
                let mut c = ours();
                for n in 1..=before {
                    save(&mut c, &volume(n)).unwrap();
                }
                c.cut = Some(c.operations + cut);
                assert_eq!(save(&mut c, &volume(9)), Err(Broken));
                assert_eq!(load(&c), volume(before));
                c.cut = None;
                save(&mut c, &volume(8)).unwrap();
                assert_eq!(load(&c), volume(8));
            }
        }
    }
    #[test]
    fn damaged() {
        let mut c = ours();
        c.data[Part::Settings.range()].fill(0);
        assert_eq!(load(&c), Settings::default());
        save(&mut c, &volume(3)).unwrap();
        save(&mut c, &volume(4)).unwrap();
        c.data[0x70_1010] ^= 1;
        assert_eq!(load(&c), volume(3));
        // A length that leads out of the sector
        c.data[0x70_0008..0x70_000C].fill(0xFF);
        assert_eq!(load(&c), Settings::default());
    }
    /// No header, first stage or version of ours: nothing is read as settings, and nothing written.
    #[test]
    fn a_flash_that_is_not_ours() {
        let changes: [fn(&mut Chip); 5] = [
            |c| c.data[0] ^= 1,
            |c| c.data[4] ^= 1,
            |c| c.data[0x7F_C000..0x7F_D000].fill(0xFF),
            |c| c.data[Part::First.range()].fill(0xFF),
            |c| c.data.fill(0xFF),
        ];
        for change in changes {
            let mut c = ours();
            save(&mut c, &volume(3)).unwrap();
            change(&mut c);
            let (before, operations) = (c.data.clone(), c.operations);
            assert_eq!(load(&c), Settings::default());
            assert_eq!(save(&mut c, &volume(4)), Err(Broken));
            assert!(c.data == before && c.operations == operations);
        }
    }
}
