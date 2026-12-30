//! What an app's ELF file holds: the program, and the title and icon that [`about!`](crate::about) puts in it.
use crate::card;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// The image of an app ends below: as for the loader over USB and the emulator (`link.x`).
pub const LARGEST: u32 = 0x50_0000;
const MEMORY: u32 = gpcv2247f::mem::SDRAM_SIZE;

/// Why a file cannot be started. As a text (`{}`) it says so in a few words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// No ELF file at all
    NotAnApp,
    /// An ELF file for another kind of processor or system
    NotForThisCamera,
    /// Cut short, or it contradicts itself
    Damaged,
    /// It would not fit in the memory, wherever other things are
    TooLarge,
    /// The memory that is free now is not enough
    NoMemory,
    Card(card::Error),
}
impl From<card::Error> for Error {
    fn from(e: card::Error) -> Error {
        Error::Card(e)
    }
}
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.write_str(match self {
            Error::NotAnApp => "not an app",
            Error::NotForThisCamera => "not made for this camera",
            Error::Damaged => "the file is damaged: copy it again",
            Error::TooLarge => "too large for the camera",
            Error::NoMemory => "not enough free memory",
            Error::Card(e) => return e.fmt(f),
        })
    }
}

/// Where a file comes from, in pieces.
pub trait Source {
    /// Fills `to` with what is at `at`; [`Error::Damaged`] if the file ends before.
    fn read_at(&mut self, at: u32, to: &mut [u8]) -> Result<(), Error>;
}
impl Source for &[u8] {
    fn read_at(&mut self, at: u32, to: &mut [u8]) -> Result<(), Error> {
        let from = self.get(at as usize..).and_then(|d| d.get(..to.len()));
        to.copy_from_slice(from.ok_or(Error::Damaged)?);
        Ok(())
    }
}
impl Source for card::File {
    fn read_at(&mut self, at: u32, to: &mut [u8]) -> Result<(), Error> {
        if at as u64 + to.len() as u64 > self.size() {
            return Err(Error::Damaged);
        }
        self.seek(at as u64)?;
        match self.read(to)? == to.len() {
            true => Ok(()),
            false => Err(Error::Damaged),
        }
    }
}

/// A square picture. Pixels of the colour [`Icon::CLEAR`] are not drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    /// 32 is usual, 64 the most
    pub side: u32,
    /// In rows from the top left corner, RGB565
    pub pixels: Vec<u16>,
}
impl Icon {
    pub const CLEAR: u16 = 0xF81F;
}

/// What a file says of itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub title: Option<String>,
    pub icon: Option<Icon>,
}

/// The section of [`about!`](crate::about): length of the title, side of the icon, title, pixels with the low byte first.
#[doc(hidden)]
pub const fn about_section<const N: usize>(title: &str, icon: &[u8]) -> [u8; N] {
    let (title, mut out) = (title.as_bytes(), [0; N]);
    assert!(title.len() <= 40, "a title has 40 bytes at most");
    let mut side = 0;
    while 2 * side * side < icon.len() {
        side += 8;
    }
    assert!(
        2 * side * side == icon.len() && side <= 64,
        "an icon is a square of 32 or 64 pixels, see sdk/icon.py"
    );
    (out[0], out[1]) = (title.len() as u8, side as u8);
    let mut i = 0;
    while i < title.len() {
        out[2 + i] = title[i];
        i += 1;
    }
    let mut i = 0;
    while i < icon.len() {
        out[2 + title.len() + i] = icon[i];
        i += 1;
    }
    out
}
fn about(d: &[u8]) -> Option<About> {
    let ([length, side], rest) = d.split_first_chunk()?;
    let (title, pixels) = rest.split_at_checked(*length as usize)?;
    let side = *side as usize;
    let icon = pixels.get(..2 * side * side).filter(|_| (1..=64).contains(&side));
    Some(About {
        title: Some(String::from_utf8_lossy(title).into_owned()).filter(|t| !t.trim().is_empty()),
        icon: icon.map(|d| Icon {
            side: side as u32,
            pixels: d.as_chunks().0.iter().map(|b| u16::from_le_bytes(*b)).collect(),
        }),
    })
}

struct Segment {
    offset: u32,
    address: u32,
    length: u32,
}
struct Layout {
    entry: u32,
    segments: Vec<Segment>,
    /// End of the image, which begins at 0
    end: u32,
    sections: [u32; 3],
}

fn half(d: &[u8], at: usize) -> u32 {
    d[at] as u32 | (d[at + 1] as u32) << 8
}
fn word(d: &[u8], at: usize) -> u32 {
    half(d, at) | half(d, at + 2) << 16
}

fn layout(file: &mut impl Source) -> Result<Layout, Error> {
    let mut head = [0; 52];
    let mut magic = [0; 4];
    let whole = file.read_at(0, &mut magic).and_then(|_| file.read_at(0, &mut head));
    if magic != *b"\x7fELF" {
        // What cannot be read is another matter than what is something else
        return Err(match whole {
            Err(Error::Card(e)) => Error::Card(e),
            _ => Error::NotAnApp,
        });
    }
    whole?;
    // 32 bits, low byte first, a program linked at fixed addresses, ARM
    if head[4..6] != [1, 1] || half(&head, 16) != 2 || half(&head, 18) != 40 {
        return Err(Error::NotForThisCamera);
    }
    let (entry, table, count) = (word(&head, 24), word(&head, 28), half(&head, 44));
    if half(&head, 42) != 32 || count > 64 {
        return Err(Error::Damaged);
    }
    let (mut segments, mut end) = (Vec::new(), 0);
    for i in 0..count {
        let mut h = [0; 32];
        file.read_at(table.checked_add(32 * i).ok_or(Error::Damaged)?, &mut h)?;
        const LOAD: u32 = 1;
        if word(&h, 0) != LOAD {
            continue;
        }
        let s = Segment {
            offset: word(&h, 4),
            address: word(&h, 8),
            length: word(&h, 16),
        };
        let in_memory = word(&h, 20);
        if s.address != word(&h, 12) || in_memory < s.length {
            return Err(Error::Damaged);
        }
        // Linked for other addresses than those of this memory?
        if s.address >= MEMORY {
            return Err(Error::NotForThisCamera);
        }
        if in_memory > MEMORY - s.address || (s.length > 0 && s.address + s.length.min(MEMORY) > LARGEST) {
            return Err(Error::TooLarge);
        }
        if s.length > 0 {
            // Its last byte is there: a file cut short is found before it is read whole
            let last = s.offset.checked_add(s.length - 1).ok_or(Error::Damaged)?;
            file.read_at(last, &mut [0])?;
            end = end.max(s.address + s.length);
            segments.push(s);
        }
    }
    segments.sort_by_key(|s| s.address);
    let overlap = segments.windows(2).any(|s| s[0].address + s[0].length > s[1].address);
    let inside = |s: &Segment| (s.address..s.address + s.length).contains(&entry);
    if overlap || !entry.is_multiple_of(4) || !segments.iter().any(inside) {
        return Err(Error::Damaged);
    }
    Ok(Layout {
        entry,
        segments,
        end,
        sections: [word(&head, 32), half(&head, 48), half(&head, 50)],
    })
}

/// The sections of ours, `.h92.` and a name, as far as there are any: a file without is an app too.
fn section(file: &mut impl Source, layout: &Layout, name: &str) -> Result<Option<Vec<u8>>, Error> {
    const MOST: u32 = 2 + 255 + 2 * 64 * 64;
    let [table, count, names] = layout.sections;
    let mut header = |i: u32| -> Result<[u8; 40], Error> {
        let mut h = [0; 40];
        file.read_at(table.checked_add(40 * i).ok_or(Error::Damaged)?, &mut h)?;
        Ok(h)
    };
    if table == 0 || names >= count || count > 256 {
        return Ok(None);
    }
    let headers: Vec<[u8; 40]> = (0..count).map(&mut header).collect::<Result<_, _>>()?;
    let names = &headers[names as usize];
    let mut text = vec![0; word(names, 20).min(0x4000) as usize];
    file.read_at(word(names, 16), &mut text)?;
    for h in &headers {
        let called = text
            .get(word(h, 0) as usize..)
            .and_then(|t| t.split(|b| *b == 0).next());
        if called == Some(name.as_bytes()) && word(h, 20) <= MOST {
            let mut d = vec![0; word(h, 20) as usize];
            file.read_at(word(h, 16), &mut d)?;
            return Ok(Some(d));
        }
    }
    Ok(None)
}

/// Whether this program could start that file, and what the file says of itself. Reads little of it.
pub fn inspect(mut file: impl Source) -> Result<About, Error> {
    let layout = layout(&mut file)?;
    let d = section(&mut file, &layout, ".h92.about")?;
    Ok(d.and_then(|d| about(&d)).unwrap_or_default())
}

/// An app in memory, ready for [`exec::start`](crate::exec::start).
pub struct Program {
    pub(crate) entry: u32,
    /// What goes to address 0, a multiple of 16 bytes; then room for [`TAIL`] words
    pub(crate) image: Vec<u32>,
}
/// Words that `exec` needs behind an image.
pub(crate) const TAIL: usize = 32;

impl Program {
    /// One that lies somewhere as it must be at address 0, where it also starts.
    pub fn from_image(d: &[u8]) -> Result<Program, Error> {
        let words = d.len().next_multiple_of(16) / 4 + TAIL;
        let mut image = Vec::new();
        image.try_reserve_exact(words).map_err(|_| Error::NoMemory)?;
        let word = |b: &[u8]| u32::from_le_bytes(core::array::from_fn(|i| b.get(i).copied().unwrap_or(0)));
        image.extend(d.chunks(4).map(word));
        image.resize(words, 0);
        Ok(Program { entry: 0, image })
    }
    /// Reads the program out of an ELF file.
    pub fn read(mut file: impl Source) -> Result<Program, Error> {
        let layout = layout(&mut file)?;
        let words = layout.end.next_multiple_of(16) as usize / 4 + TAIL;
        let mut image = Vec::new();
        image.try_reserve_exact(words).map_err(|_| Error::NoMemory)?;
        image.resize(words, 0u32);
        // SAFETY: every byte pattern is a number, and the bytes are those of the numbers
        let bytes = unsafe { core::slice::from_raw_parts_mut(image.as_mut_ptr().cast::<u8>(), 4 * words) };
        for s in &layout.segments {
            file.read_at(s.offset, &mut bytes[s.address as usize..][..s.length as usize])?;
        }
        Ok(Program {
            entry: layout.entry,
            image,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An ELF file with one segment at 0 and a section `.h92.about`.
    fn elf(code: &[u8], in_memory: u32, note: &[u8]) -> Vec<u8> {
        let mut f = b"\x7fELF\x01\x01\x01\0\0\0\0\0\0\0\0\0".to_vec();
        let words = |f: &mut Vec<u8>, w: &[u32]| f.extend(w.iter().flat_map(|w| w.to_le_bytes()));
        let names = b"\0.h92.about\0";
        let (at_code, at_note) = (84, 84 + code.len() as u32);
        let at_names = at_note + note.len() as u32;
        let table = at_names + names.len() as u32;
        words(
            &mut f,
            &[
                2 | 40 << 16,
                1,
                0,
                52,
                table,
                0,
                52 | 32 << 16,
                1 | 40 << 16,
                3 | 2 << 16,
            ],
        );
        words(&mut f, &[1, at_code, 0, 0, code.len() as u32, in_memory, 5, 4]);
        f.extend(code);
        f.extend(note);
        f.extend(names);
        words(&mut f, &[0; 10]);
        words(&mut f, &[1, 1, 2, 0, at_note, note.len() as u32, 0, 0, 1, 0]);
        words(&mut f, &[0, 3, 0, 0, at_names, names.len() as u32, 0, 0, 1, 0]);
        f
    }
    fn error(f: &[u8]) -> Option<Error> {
        let inspected = inspect(f).err();
        assert_eq!(inspected, Program::read(f).err());
        inspected
    }

    #[test]
    fn a_plain_image() {
        let p = Program::from_image(&[1, 0, 0, 0, 2]).unwrap();
        assert_eq!(
            (p.entry, p.image.len(), &p.image[..4]),
            (0, 4 + TAIL, &[1, 2, 0, 0][..])
        );
    }
    #[test]
    fn a_good_file() {
        let icon: Vec<u8> = (0..2 * 32 * 32).map(|i| i as u8).collect();
        let note: [u8; 2 + 5 + 2048] = about_section("Büro", &icon);
        let f = elf(&[1, 2, 3, 4, 5], 100, &note);
        let about = inspect(&f[..]).unwrap();
        assert_eq!(about.title.as_deref(), Some("Büro"));
        let icon = about.icon.unwrap();
        assert_eq!((icon.side, icon.pixels.len(), icon.pixels[1]), (32, 1024, 0x0302));
        let p = Program::read(&f[..]).unwrap();
        assert_eq!((p.entry, p.image.len()), (0, 4 + TAIL));
        assert_eq!(p.image[..3], [0x0403_0201, 5, 0]);
    }
    #[test]
    fn nothing_about_itself() {
        assert_eq!(inspect(&elf(&[0; 8], 8, b"")[..]), Ok(About::default()));
        assert_eq!(inspect(&elf(&[0; 8], 8, b"\x09\x20abc")[..]), Ok(About::default()));
        // Without any table of sections
        let mut f = elf(&[0; 8], 8, b"");
        f[32..36].fill(0);
        assert_eq!(inspect(&f[..]), Ok(About::default()));
    }
    #[test]
    fn bad_files() {
        let good = elf(&[0; 8], 8, b"");
        assert_eq!(error(b""), Some(Error::NotAnApp));
        assert_eq!(error(&vec![0; 1000]), Some(Error::NotAnApp));
        assert_eq!(error(&good[..30]), Some(Error::Damaged));
        assert_eq!(error(&good[..86]), Some(Error::Damaged));
        let changed = |at: usize, to: &[u8]| {
            let mut f = good.clone();
            f[at..at + to.len()].copy_from_slice(to);
            error(&f)
        };
        // 64 bits; another processor; another place in the memory
        assert_eq!(changed(4, &[2]), Some(Error::NotForThisCamera));
        assert_eq!(changed(18, &[62]), Some(Error::NotForThisCamera));
        let elsewhere = 0x0800_0000u32.to_le_bytes();
        assert_eq!(
            changed(60, &[elsewhere, elsewhere].concat()),
            Some(Error::NotForThisCamera)
        );
        // Starts outside of itself; needs more than there is
        assert_eq!(changed(24, &[8]), Some(Error::Damaged));
        assert_eq!(changed(72, &0x80_0001u32.to_le_bytes()), Some(Error::TooLarge));
        assert_eq!(changed(68, &0x50_0001u32.to_le_bytes()).is_some(), true);
        assert_eq!(changed(56, &[0xFF; 4]), Some(Error::Damaged));
    }
    /// No file, whatever is in it, makes the camera panic.
    #[test]
    fn any_byte_wrong() {
        let good = elf(&[7; 40], 64, &about_section::<{ 2 + 3 }>("abc", &[]));
        for at in 0..good.len() {
            for value in [0, 1, 0x7F, 0x80, 0xFF] {
                let mut f = good.clone();
                f[at] = value;
                let _ = inspect(&f[..]);
                // As a program it may ask for 5 MiB: fine
                let _ = Program::read(&f[..]);
            }
        }
    }
}
