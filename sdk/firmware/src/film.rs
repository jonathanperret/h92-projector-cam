//! Reads videos: AVI files with Motion JPEG and PCM sound, with an index. Those of [`crate::avi`], of the stock firmware,
//! and of other programs.
//!
//! Sound and pictures are found by the index, each at their time: a file may hold a second of pictures before their sound.
use crate::board::{FileError, Reading};
use alloc::boxed::Box;
use alloc::vec::Vec;

#[derive(Clone, Copy, Default)]
struct Block {
    at: u32,
    len: u32,
}
#[derive(Clone, Copy)]
struct Pcm {
    stream: u8,
    rate: u32,
    channels: u32,
    /// Of one sample of one channel: 1 or 2
    bytes: u32,
}
struct Header {
    /// The number of the stream with the pictures, as in the names of its blocks
    stream: u8,
    /// Pictures in `scale` seconds
    rate: u32,
    scale: u32,
    pictures: u32,
    sound: Option<Pcm>,
}

pub struct Film {
    file: Box<dyn Reading>,
    header: Header,
    /// Where `movi` is, and the index
    movi: u32,
    index: Block,
    pictures: Vec<Block>,
    sounds: Vec<Block>,
    /// Sound samples before each block
    before: Vec<u32>,
    samples: u32,
}

const fn half(d: &[u8], at: usize) -> u32 {
    d[at] as u32 | (d[at + 1] as u32) << 8
}
const fn word(d: &[u8], at: usize) -> u32 {
    half(d, at) | half(d, at + 2) << 16
}
/// The parts of a list: name and content.
fn parts(mut d: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    core::iter::from_fn(move || {
        let (name, rest) = d.split_at_checked(8)?;
        let len = word(name, 4) as usize;
        let content = rest.get(..len)?;
        d = rest.get(len + len % 2..).unwrap_or(&[]);
        Some((&name[..4], content))
    })
}

impl Header {
    fn parse(hdrl: &[u8]) -> Option<Header> {
        let mut main = None;
        let mut sound = None;
        let mut film = None;
        let mut stream = 0;
        for (name, d) in parts(hdrl) {
            if name == b"avih" && d.len() >= 20 {
                main = Some((word(d, 0), word(d, 16)));
            }
            let Some(d) = d.strip_prefix(b"strl").filter(|_| name == b"LIST") else {
                continue;
            };
            let part = |wanted: &[u8]| parts(d).find(|(n, _)| *n == wanted).map(|p| p.1);
            let (head, format) = (part(b"strh")?, part(b"strf")?);
            if head.len() < 36 || format.len() < 16 {
                return None;
            }
            if head.starts_with(b"vids") && film.is_none() {
                film = Some((stream, word(head, 24), word(head, 20)));
            }
            if head.starts_with(b"auds") && sound.is_none() {
                let pcm = Pcm {
                    stream,
                    rate: word(format, 4),
                    channels: half(format, 2),
                    bytes: half(format, 14) / 8,
                };
                // 0xFFFE: PCM too, with more about it. Without sound rather than not at all
                let known = matches!(half(format, 0), 1 | 0xFFFE)
                    && (8000..=48_000).contains(&pcm.rate)
                    && (1..=2).contains(&pcm.channels)
                    && matches!(half(format, 14), 8 | 16);
                sound = known.then_some(pcm);
            }
            stream += 1;
        }
        let (micros, pictures) = main?;
        let (stream, mut rate, mut scale) = film?;
        let likely = |rate: u32, scale: u32| scale > 0 && (1..=120).contains(&(rate / scale));
        if !likely(rate, scale) {
            (rate, scale) = (1_000_000, micros);
        }
        if !likely(rate, scale) {
            (rate, scale) = (30, 1);
        }
        Some(Header {
            stream,
            rate,
            scale,
            pictures,
            sound,
        })
    }
}

/// The stream of a block's name, if the name is one, and whether it is sound.
fn stream(name: &[u8]) -> Option<(u8, bool)> {
    let digit = |b: u8| b.is_ascii_digit().then(|| b - b'0');
    let number = digit(name[0])? * 10 + digit(name[1])?;
    match &name[2..4] {
        b"dc" | b"db" => Some((number, false)),
        b"wb" => Some((number, true)),
        _ => None,
    }
}
fn push<T>(to: &mut Vec<T>, new: T) -> Result<(), FileError> {
    to.try_reserve(1).map_err(|_| FileError::Failed)?;
    to.push(new);
    Ok(())
}

impl Film {
    /// Reads the header, not the index: enough for [`Film::cover`] and [`Film::millis`].
    pub fn open(mut file: Box<dyn Reading>) -> Result<Film, FileError> {
        const LARGEST_HEADER: usize = 64 << 10;
        let size = file.size().min(u32::MAX as u64) as u32;
        let mut top = [0; 12];
        file.read_at(0, &mut top)?;
        if !top.starts_with(b"RIFF") || !top.ends_with(b"AVI ") {
            return Err(FileError::Failed);
        }
        let (mut header, mut movi, mut index) = (None, None, Block::default());
        let mut at = 12;
        while at < size - 12 {
            file.read_at(at as u64, &mut top)?;
            let len = word(&top, 4);
            match (&top[..4], &top[8..]) {
                (b"LIST", b"hdrl") if len as usize <= LARGEST_HEADER && len > 4 => {
                    let mut d = alloc::vec![0; len as usize - 4];
                    file.read_at(at as u64 + 12, &mut d)?;
                    header = Header::parse(&d);
                }
                (b"LIST", b"movi") => movi = Some(at + 8),
                (b"idx1", _) => index = Block { at: at + 8, len },
                _ => {}
            }
            match at.checked_add(8 + len % 2).and_then(|a| a.checked_add(len)) {
                Some(next) => at = next,
                None => break,
            }
        }
        let (Some(header), Some(movi)) = (header, movi) else {
            return Err(FileError::Failed);
        };
        Ok(Film {
            file,
            header,
            movi,
            index,
            pictures: Vec::new(),
            sounds: Vec::new(),
            before: Vec::new(),
            samples: 0,
        })
    }

    /// The first picture: a JPEG file.
    pub fn cover(&mut self) -> Result<Vec<u8>, FileError> {
        let mut at = self.movi + 4;
        // Sound may come first
        for _ in 0..64 {
            let mut top = [0; 8];
            self.file.read_at(at as u64, &mut top)?;
            let len = word(&top, 4);
            if &top[..4] == b"LIST" {
                at += 12;
                continue;
            }
            if stream(&top) == Some((self.header.stream, false)) && len > 0 {
                return self.block(Block { at: at + 8, len });
            }
            at = at
                .checked_add(8 + len % 2)
                .and_then(|a| a.checked_add(len))
                .ok_or(FileError::Failed)?;
        }
        Err(FileError::Failed)
    }

    /// Makes the rest work.
    pub fn read_index(&mut self) -> Result<(), FileError> {
        const PIECE: u32 = 16 << 10;
        let size = self.file.size();
        let len = (self.index.len as u64).min(size.saturating_sub(self.index.at as u64)) as u32 / 16 * 16;
        let mut piece = alloc::vec![0; PIECE.min(len) as usize];
        // Places count from `movi`, or from the start of the file
        let mut from = None;
        for at in (0..len).step_by(PIECE as usize) {
            let piece = &mut piece[..PIECE.min(len - at) as usize];
            self.file.read_at((self.index.at + at) as u64, piece)?;
            for entry in piece.as_chunks::<16>().0 {
                let Some((stream, is_sound)) = stream(entry) else {
                    continue;
                };
                let (at, len) = (word(entry, 8), word(entry, 12));
                let from = match from {
                    Some(from) => from,
                    None => {
                        let mut there = [0; 4];
                        let relative = self.file.read_at(self.movi as u64 + at as u64, &mut there);
                        let base = if relative.is_ok() && there == entry[..4] {
                            self.movi
                        } else {
                            0
                        };
                        *from.insert(base)
                    }
                };
                let at = from
                    .checked_add(at)
                    .and_then(|a| a.checked_add(8))
                    .ok_or(FileError::Failed)?;
                let block = Block { at, len };
                if at as u64 + len as u64 > size {
                    return Err(FileError::Failed);
                }
                match self.header.sound {
                    Some(pcm) if is_sound && stream == pcm.stream => {
                        push(&mut self.sounds, block)?;
                        push(&mut self.before, self.samples)?;
                        self.samples = self.samples.saturating_add(len / (pcm.channels * pcm.bytes));
                    }
                    _ if !is_sound && stream == self.header.stream => push(&mut self.pictures, block)?,
                    _ => {}
                }
            }
        }
        match self.pictures.is_empty() {
            true => Err(FileError::Failed),
            false => Ok(()),
        }
    }

    /// How long it is.
    pub fn millis(&self) -> u64 {
        let pictures = match self.pictures.len() {
            0 => self.header.pictures,
            n => n as u32,
        };
        let sound = self
            .header
            .sound
            .map_or(0, |p| self.samples as u64 * 1000 / p.rate as u64);
        (pictures as u64 * 1000 * self.header.scale as u64 / self.header.rate as u64).max(sound)
    }
    /// The number of the picture at a time; the last one stays.
    pub fn picture_at(&self, micros: u64) -> usize {
        let n = micros as u128 * self.header.rate as u128 / (self.header.scale as u128 * 1_000_000);
        (n as usize).min(self.pictures.len().saturating_sub(1))
    }
    /// A JPEG file; empty for one that is the same as the one before.
    pub fn picture(&mut self, number: usize) -> Result<Vec<u8>, FileError> {
        self.block(*self.pictures.get(number).ok_or(FileError::Failed)?)
    }
    fn block(&mut self, b: Block) -> Result<Vec<u8>, FileError> {
        if b.at as u64 + b.len as u64 > self.file.size() {
            return Err(FileError::Failed);
        }
        let mut d = Vec::new();
        d.try_reserve_exact(b.len as usize).map_err(|_| FileError::Failed)?;
        d.resize(b.len as usize, 0);
        self.file.read_at(b.at as u64, &mut d)?;
        Ok(d)
    }

    /// Sound samples a second, if there is sound that we can play.
    pub fn sound_rate(&self) -> Option<u32> {
        let any = !self.sounds.is_empty();
        self.header.sound.filter(|_| any).map(|p| p.rate)
    }
    /// Sound from sample `from` on, in one channel: at most `most` samples, and fewer at the end of a block. None at
    /// the end.
    pub fn sound(&mut self, from: u32, most: usize) -> Result<Vec<i16>, FileError> {
        let Some(pcm) = self.header.sound.filter(|_| from < self.samples) else {
            return Ok(Vec::new());
        };
        // The last block that starts there or before: never an empty one, as `from` is before the end
        let i = self.before.partition_point(|b| *b <= from) - 1;
        let size = pcm.channels * pcm.bytes;
        let skipped = from - self.before[i];
        let n = (self.sounds[i].len / size - skipped).min(most as u32);
        let d = self.block(Block {
            at: self.sounds[i].at + skipped * size,
            len: n * size,
        })?;
        let sample = |d: &[u8]| match *d {
            [low, high] => i16::from_le_bytes([low, high]) as i32,
            [one] => (one as i32 - 128) << 8,
            _ => 0,
        };
        let mix = |d: &[u8]| d.chunks(pcm.bytes as usize).map(sample).sum::<i32>() / pcm.channels as i32;
        Ok(d.chunks(size as usize).map(|d| mix(d) as i16).collect())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::avi::{Avi, Sink};
    use alloc::vec;

    pub struct Memory(pub Vec<u8>);
    impl Reading for Memory {
        fn size(&self) -> u64 {
            self.0.len() as u64
        }
        fn read_at(&mut self, at: u64, to: &mut [u8]) -> Result<(), FileError> {
            let from = self.0.get(at as usize..at as usize + to.len());
            to.copy_from_slice(from.ok_or(FileError::Failed)?);
            Ok(())
        }
    }
    impl Sink for Memory {
        fn write(&mut self, data: &[u8]) -> Result<(), FileError> {
            self.0.extend_from_slice(data);
            Ok(())
        }
        fn rewrite_start(&mut self, data: &[u8]) -> Result<(), FileError> {
            self.0[..data.len()].copy_from_slice(data);
            Ok(())
        }
    }
    /// 20 pictures in each second, whose bytes are their numbers; the sound of a second has its number
    pub fn a_film(seconds: u8) -> Vec<u8> {
        let mut avi = Avi::new(Memory(vec![]), (960, 720)).unwrap();
        for s in 0..seconds {
            for i in 0..20 {
                avi.picture(&vec![20 * s + i; 101 + i as usize]).unwrap();
            }
            avi.sound(&[s as i16; 16_000]).unwrap();
        }
        avi.finish().unwrap().0
    }
    fn open(d: Vec<u8>) -> Result<Film, FileError> {
        Film::open(Box::new(Memory(d)))
    }

    #[test]
    fn our_own_file() {
        let mut f = open(a_film(3)).unwrap();
        assert_eq!((f.cover().unwrap(), f.millis()), (vec![0; 101], 3000));
        f.read_index().unwrap();
        assert_eq!((f.millis(), f.sound_rate()), (3000, Some(16_000)));
        assert_eq!(
            (f.picture_at(0), f.picture_at(1_049_000), f.picture_at(1_051_000)),
            (0, 20, 21)
        );
        assert_eq!(f.picture_at(9_000_000), 59);
        assert_eq!(f.picture(21).unwrap(), vec![21; 102]);
        assert_eq!(f.sound(15_990, 100).unwrap(), [0; 10]);
        assert_eq!(f.sound(16_000, 100).unwrap(), [1; 100]);
        assert_eq!(f.sound(48_000, 100).unwrap(), []);
    }
    /// Places from the start of the file, stereo of 8 bits, a list inside `movi`, an unlikely rate
    #[test]
    fn a_file_of_another_kind() {
        let chunk = |name: &[u8], d: &[u8]| {
            let mut c = [name, &(d.len() as u32).to_le_bytes(), d].concat();
            c.resize(c.len().next_multiple_of(2), 0);
            c
        };
        let words = |w: &[u32]| w.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
        let avih = chunk(b"avih", &words(&[100_000, 0, 0, 0, 2]));
        let mut vids = b"vids".to_vec();
        vids.resize(48, 0);
        let mut auds = vids.clone();
        auds[..4].copy_from_slice(b"auds");
        let strl = |head: &[u8], format: &[u32]| {
            let d = [b"strl", &chunk(b"strh", head)[..], &chunk(b"strf", &words(format))].concat();
            chunk(b"LIST", &d)
        };
        let sound = strl(&auds, &[2 << 16 | 1, 22_050, 44_100, 8 << 16 | 2]);
        let hdrl = [b"hdrl", &avih[..], &sound, &strl(&vids, &[40, 0, 0, 0])].concat();
        let mut d = [b"RIFF\0\0\0\0AVI ", &chunk(b"LIST", &hdrl)[..]].concat();
        let blocks = [
            (b"00wb", vec![128, 130, 0, 0]),
            (b"01dc", vec![7; 5]),
            (b"01dc", vec![]),
        ];
        let mut inside = b"rec ".to_vec();
        let start = d.len() + 12 + 8;
        let mut index = vec![];
        for (name, block) in &blocks {
            index.extend(
                [
                    &name[..],
                    &words(&[0, (start + inside.len()) as u32, block.len() as u32]),
                ]
                .concat(),
            );
            inside.extend(chunk(&name[..], block));
        }
        d.extend(chunk(b"LIST", &[b"movi", &chunk(b"LIST", &inside)[..]].concat()));
        d.extend(chunk(b"idx1", &index));
        let mut f = open(d.clone()).unwrap();
        assert_eq!((f.cover().unwrap(), f.millis()), (vec![7; 5], 200));
        f.read_index().unwrap();
        assert_eq!((f.sound_rate(), f.picture_at(150_000)), (Some(22_050), 1));
        assert_eq!((f.picture(0).unwrap(), f.picture(1).unwrap()), (vec![7; 5], vec![]));
        assert_eq!(f.sound(0, 100).unwrap(), [256, -32768]);
        // Cut off anywhere, it is refused or read, and nothing worse
        for n in 0..d.len() {
            if let Ok(mut f) = open(d[..n].to_vec()) {
                let _ = f.cover();
                let _ = f.read_index();
                assert!(f.pictures.iter().all(|b| (b.at + b.len) as usize <= n));
            }
        }
    }
    #[test]
    fn no_film_at_all() {
        for d in [vec![], vec![0; 100], b"RIFF\0\0\0\0AVI ".to_vec(), vec![0xFF; 5000]] {
            assert!(open(d).is_err());
        }
        // Any one byte of a header can be wrong
        let good = a_film(1);
        for at in 0..512 {
            for wrong in [0, 0xFF] {
                let mut d = good.clone();
                d[at] = wrong;
                if let Ok(mut f) = open(d) {
                    let _ = (f.cover(), f.read_index(), f.millis(), f.sound(5, 100));
                    let _ = f.picture(f.picture_at(500_000));
                }
            }
        }
    }
}
