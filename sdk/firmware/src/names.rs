//! Names of photos and videos on the card. The stock firmware shows files with such names only.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A kind of file: `PHO00012.JPG` in `PHOTO`, for example.
pub struct Kind {
    pub folder: &'static str,
    letters: &'static str,
    end: &'static str,
}
pub static PHOTOS: Kind = Kind {
    folder: "PHOTO",
    letters: "PHO",
    end: ".JPG",
};
pub static VIDEOS: Kind = Kind {
    folder: "VIDEO",
    letters: "MOV",
    end: ".AVI",
};
const LAST: u32 = 99_999;

impl Kind {
    pub fn number(&self, name: &str) -> Option<u32> {
        let (head, digits, end) = (name.get(..3)?, name.get(3..8)?, name.get(8..)?);
        let ours = head.eq_ignore_ascii_case(self.letters) && end.eq_ignore_ascii_case(self.end);
        (ours && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse().ok())?
    }
    /// The name without its end.
    pub fn title(&self, number: u32) -> String {
        format!("{}{number:05}", self.letters)
    }
    pub fn path(&self, number: u32) -> String {
        format!("{}/{}{}", self.folder, self.title(number), self.end)
    }
    /// The number for the next file: after the highest, or a free one if there is none after it.
    pub fn next<'a>(&self, names: impl Iterator<Item = &'a str>) -> Option<u32> {
        let mut taken: Vec<u32> = names.filter_map(|n| self.number(n)).collect();
        taken.sort_unstable();
        taken.dedup();
        match taken.last() {
            None => Some(0),
            Some(n) if *n < LAST => Some(n + 1),
            Some(_) => (0..).zip(&taken).find(|(i, n)| i != *n).map(|(i, _)| i),
        }
    }
}
/// Whether it is a file of one of these kinds, that was not hidden: a Mac puts `._A.MP3` beside `A.MP3`
pub fn is_kind(name: &str, ends: &[&str]) -> bool {
    let end = name.rsplit_once('.').map_or("", |n| n.1);
    !name.starts_with('.') && ends.iter().any(|e| end.eq_ignore_ascii_case(e))
}
/// Without what tells the kind of file
pub fn title(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |n| n.0)
}
pub fn after(number: u32) -> Option<u32> {
    (number < LAST).then_some(number + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(PHOTOS.number("PHO00012.JPG"), Some(12));
        assert_eq!(PHOTOS.number("pho99999.jpg"), Some(99_999));
        assert_eq!(VIDEOS.number("MOV00012.AVI"), Some(12));
        for other in [
            "PHO0012.JPG",
            "PHO00012.JPEG",
            "MOV00012.AVI",
            "PHO+0012.JPG",
            "Été à la mer.jpg",
            "",
        ] {
            assert_eq!(PHOTOS.number(other), None, "{other}");
        }
        assert_eq!(PHOTOS.path(7), "PHOTO/PHO00007.JPG");
    }
    #[test]
    fn numbers() {
        assert_eq!(PHOTOS.next([].into_iter()), Some(0));
        assert_eq!(PHOTOS.next(["PHO00003.JPG", "x", "PHO00001.JPG"].into_iter()), Some(4));
        assert_eq!(
            PHOTOS.next(["PHO99999.JPG", "PHO00000.JPG", "PHO00002.JPG"].into_iter()),
            Some(1)
        );
        let all: Vec<String> = (0..=LAST).map(|n| PHOTOS.title(n) + ".JPG").collect();
        assert_eq!(PHOTOS.next(all.iter().map(|n| n.as_str())), None);
    }
}
