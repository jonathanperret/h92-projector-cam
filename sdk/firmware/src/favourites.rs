//! The list of favourite photos, in the stock firmware's file and format (`docs/notes/firmware.md`).
use alloc::vec::Vec;

pub const FILE: &str = "SYSTEM/forva.bat";
const RECORD: usize = 16;
/// The stock firmware has no room for more
const MOST: usize = 8192;
/// The name with its end, and a 0
const NAME: usize = 13;
const MARKED: u8 = 0x80;

/// Its records, those of pictures that we do not show included: they stay as they are.
#[derive(Clone, Default)]
pub struct Favourites(Vec<[u8; RECORD]>);

fn name_of(record: &[u8; RECORD]) -> &[u8] {
    record[..NAME].split(|b| *b == 0).next().unwrap_or(&[])
}

/// The stock firmware's photos end with these bytes, `MJPG` first; the last one goes into the record too.
pub const TAIL: usize = 12;
pub fn note(tail: &[u8; TAIL]) -> u8 {
    if tail.starts_with(b"MJPG") {
        tail[TAIL - 1]
    } else {
        0
    }
}

impl Favourites {
    pub fn from_file(file: &[u8]) -> Favourites {
        let records = file.as_chunks().0.iter().copied();
        Favourites(records.filter(|r| r[0] != 0).take(MOST).collect())
    }
    pub fn to_file(&self) -> Vec<u8> {
        self.0.concat()
    }
    /// In the order in which they were marked.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().filter_map(|r| core::str::from_utf8(name_of(r)).ok())
    }
    pub fn has(&self, name: &str) -> bool {
        self.0.iter().any(|r| name_of(r).eq_ignore_ascii_case(name.as_bytes()))
    }
    /// `note`: [`note`] of the photo. False if there is no room for it.
    pub fn add(&mut self, name: &str, note: u8) -> bool {
        if self.has(name) {
            return true;
        }
        if name.len() >= NAME || self.0.len() >= MOST {
            return false;
        }
        let mut record = [0; RECORD];
        record[..name.len()].copy_from_slice(name.as_bytes());
        (record[NAME], record[NAME + 1]) = (MARKED, note);
        self.0.push(record);
        true
    }
    /// Whether it was there.
    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.0.len();
        self.0.retain(|r| !name_of(r).eq_ignore_ascii_case(name.as_bytes()));
        self.0.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_file() {
        let mut f = Favourites::default();
        assert!(f.add("PHO00007.JPG", 0) && f.add("PHO00003.JPG", 1) && f.add("PHO00007.JPG", 1));
        assert!(!f.add("A long name.JPG", 0));
        let file = f.to_file();
        assert_eq!(&file[..16], b"PHO00007.JPG\0\x80\0\0");
        assert_eq!((file.len(), file[30]), (32, 1));
        assert_eq!((note(b"MJPG\0\0\0\0\0\0\0\x01"), note(&[1; 12])), (1, 0));
        // A free record, one of another folder with its own bytes, and a rest
        let other = b"S0000001.JPG\0\x81\x02\x03";
        let all = [&[0; 16], &other[..], &file, b"rest"].concat();
        let mut f = Favourites::from_file(&all);
        assert_eq!(
            f.names().collect::<Vec<_>>(),
            ["S0000001.JPG", "PHO00007.JPG", "PHO00003.JPG"]
        );
        assert!(f.has("pho00003.jpg") && f.remove("PHO00007.JPG") && !f.remove("PHO00007.JPG"));
        assert_eq!(f.to_file()[..16], other[..]);
        assert_eq!(f.to_file().len(), 32);
    }
}
