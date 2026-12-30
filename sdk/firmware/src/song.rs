//! A song: an MP3 file, read and decoded part by part, for one loudspeaker.
use crate::board::{FileError, Reading};
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use mp3::{Decoder, Header, Length, Next};

/// Read at a time
const PART: usize = 16 << 10;
/// What [`mp3::next`] wants to see
const AHEAD: usize = 3 << 10;
/// Whole sectors are read faster
const SECTOR: u64 = 512;
/// So many looks for the first frame, each at a part of the file or a tag. A file without one is no song
const LOOKS: usize = 64;
/// The most samples of a frame, of one channel
pub const FRAME: usize = 1152;

/// A piece of the file, and the place in it
struct Source {
    file: Box<dyn Reading>,
    part: Vec<u8>,
    /// Where `part` begins
    start: u64,
    /// The next byte to look at
    at: u64,
}

pub struct Song {
    source: Source,
    decoder: Box<Decoder>,
    /// The frame before
    known: Option<Header>,
    out: Vec<i16>,
    /// Of the first frame, and its place
    header: Header,
    first: u64,
    millis: u64,
}

pub enum Step<'a> {
    /// At most [`FRAME`]
    Sound(&'a [i16]),
    /// A tag or damage was passed over: go on
    Nothing,
    End,
}

impl Source {
    /// The file from `at` on, [`AHEAD`] bytes or more, or all that is left; and whether it ends there.
    fn look(&mut self) -> Result<(&[u8], bool), FileError> {
        let size = self.file.size();
        let mut end = self.start + self.part.len() as u64;
        self.at = self.at.min(size);
        if self.at < self.start || end < size && self.at + AHEAD as u64 > end {
            if (self.start..=end).contains(&self.at) {
                self.part.drain(..(self.at - self.start) as usize);
                self.start = self.at;
            } else {
                self.part.clear();
                self.start = self.at / SECTOR * SECTOR;
                end = self.start;
            }
            let full = (self.start + PART as u64) / SECTOR * SECTOR;
            let had = self.part.len();
            self.part.resize(had + (full.min(size) - end) as usize, 0);
            if let Err(e) = self.file.read_at(end, &mut self.part[had..]) {
                self.part.truncate(had);
                return Err(e);
            }
            end = self.start + self.part.len() as u64;
        }
        Ok((&self.part[(self.at - self.start) as usize..], end == size))
    }
}

impl Song {
    pub fn open(file: Box<dyn Reading>) -> Result<Song, FileError> {
        let mut source = Source {
            file,
            part: Vec::with_capacity(PART),
            start: 0,
            at: 0,
        };
        for _ in 0..LOOKS {
            let (data, last) = source.look()?;
            let (skip, header) = match mp3::next(data, last, None) {
                Next::End => break,
                Next::Skip(n) => {
                    source.at += n as u64;
                    continue;
                }
                Next::Frame { skip, header } => (skip, header),
            };
            let told = Length::new(&data[skip..skip + header.bytes]).and_then(|l| l.told);
            source.at += skip as u64;
            if told.is_some() {
                // It tells the length, and is no sound
                source.at += header.bytes as u64;
            }
            let bytes = source.file.size().saturating_sub(source.at);
            let millis = match told {
                Some(frames) if frames > 0 => {
                    frames as u64 * header.samples() as u64 * 1000 / header.sample_rate as u64
                }
                _ => bytes * 8000 / header.bit_rate as u64,
            };
            return Ok(Song {
                first: source.at,
                source,
                decoder: Box::new(Decoder::new()),
                known: None,
                out: vec![0; 2 * FRAME],
                header,
                millis,
            });
        }
        Err(FileError::Failed)
    }
    /// Samples a second
    pub fn rate(&self) -> u32 {
        self.header.sample_rate
    }
    /// How long it lasts: as the file says, or as if all of it had the first frame's bit rate.
    pub fn millis(&self) -> u64 {
        self.millis
    }

    /// The next frame, or a part of the way there.
    pub fn step(&mut self) -> Result<Step<'_>, FileError> {
        let known = self.known;
        let (data, last) = self.source.look()?;
        let (skip, header) = match mp3::next(data, last, known.as_ref()) {
            Next::End => return Ok(Step::End),
            Next::Skip(n) => {
                self.source.at += n as u64;
                return Ok(Step::Nothing);
            }
            Next::Frame { skip, header } => (skip, header),
        };
        let from = (self.source.at - self.source.start) as usize + skip;
        self.source.at += (skip + header.bytes) as u64;
        if header.sample_rate != self.header.sample_rate {
            // Another song was put behind this one: it would sound too high or too low
            return Ok(Step::Nothing);
        }
        self.known = Some(header);
        let count = header.samples();
        let frame = &self.source.part[from..from + header.bytes];
        if self.decoder.frame(frame, &mut self.out).is_none() {
            // Damaged: its time passes in silence
            self.out.fill(0);
        } else if header.channels == 2 {
            for i in 0..count {
                self.out[i] = ((self.out[2 * i] as i32 + self.out[2 * i + 1] as i32) >> 1) as i16;
            }
        }
        Ok(Step::Sound(&self.out[..count]))
    }

    /// Goes on from this moment. Between frames of different bit rates it is only near.
    pub fn jump(&mut self, millis: u64) {
        let bytes = self.source.file.size().saturating_sub(self.first);
        self.source.at = self.first + bytes * millis.min(self.millis) / self.millis.max(1);
        self.known = None;
        self.decoder.reset();
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::film::tests::Memory;

    const STEREO: &[u8] = include_bytes!("../../tests/tests/mp3/44k-stereo.mp3");
    const TAGS: &[u8] = include_bytes!("../../tests/tests/mp3/16k-mono-tags.mp3");
    const VARIES: &[u8] = include_bytes!("../../tests/tests/mp3/48k-joint-vbr.mp3");

    /// The same 0.6 s `times` times, without a frame that tells the length
    pub fn a_song(times: usize) -> Vec<u8> {
        let song = open(STEREO).unwrap();
        STEREO[song.first as usize..].repeat(times)
    }
    fn open(d: &[u8]) -> Result<Song, FileError> {
        Song::open(Box::new(Memory(d.to_vec())))
    }
    pub fn all(d: &[u8]) -> Vec<i16> {
        rest(&mut open(d).unwrap())
    }
    fn rest(song: &mut Song) -> Vec<i16> {
        let mut all = vec![];
        loop {
            match song.step().unwrap() {
                Step::Sound(s) => all.extend(s),
                Step::Nothing => {}
                Step::End => return all,
            }
        }
    }
    fn loudest(s: &[i16]) -> i32 {
        s.iter().map(|s| (*s as i32).abs()).max().unwrap()
    }

    #[test]
    fn whole_songs() {
        for (d, rate) in [(STEREO, 44_100), (TAGS, 16_000), (VARIES, 48_000)] {
            let song = open(d).unwrap();
            assert_eq!(song.rate(), rate);
            let s = all(d);
            let millis = s.len() as u64 * 1000 / rate as u64;
            assert!(millis.abs_diff(song.millis()) <= 40, "{millis} {}", song.millis());
            assert!((600..800).contains(&millis) && loudest(&s) > 1000);
        }
    }
    #[test]
    fn one_ear_of_two() {
        let d = &a_song(1);
        let (mut decoder, mut both) = (Decoder::new(), [0; 2 * FRAME]);
        let first = Header::new(*d.first_chunk().unwrap()).unwrap().bytes;
        let second = Header::new(*d[first..].first_chunk().unwrap()).unwrap().bytes;
        decoder.frame(&d[..first], &mut both).unwrap();
        decoder.frame(&d[first..first + second], &mut both).unwrap();
        let mixed: Vec<i16> = both
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[l, r]| ((*l as i32 + *r as i32) >> 1) as i16)
            .collect();
        assert_eq!(all(d)[FRAME..2 * FRAME], mixed);
    }
    #[test]
    fn jumps() {
        let d = &a_song(20);
        let whole = all(d);
        let mut song = open(d).unwrap();
        song.jump(6000);
        let rest = rest(&mut song);
        let expected = whole.len() - 6 * 44_100;
        assert!(rest.len().abs_diff(expected) <= 2 * FRAME, "{} {expected}", rest.len());
        // The same samples, once the frames before are no longer missing
        let same = rest.len() - 4 * FRAME;
        assert_eq!(rest[4 * FRAME..], whole[whole.len() - same..]);
        song.jump(1 << 40);
        assert!(matches!(song.step(), Ok(Step::End)));
        song.jump(0);
        assert_eq!(super::tests::rest(&mut song), whole);
    }
    #[test]
    fn no_songs() {
        let tag_only = b"ID3\x04\0\0\x7F\x7F\x7F\x7F";
        for d in [&b""[..], b"no song", &[0; 5 << 20], &[0xFF; 100_000], tag_only] {
            assert!(open(d).is_err());
        }
    }
    #[test]
    fn a_damaged_song_goes_on() {
        let mut d = a_song(20);
        let whole = all(&d).len();
        for i in (5000..d.len() - 5000).step_by(7919) {
            d[i..i + 60].fill(0xFF);
        }
        let damaged = all(&d);
        assert!(damaged.len() > whole * 8 / 10 && loudest(&damaged) > 1000);
        // Cut in a frame
        assert!(all(&a_song(3)[..20_000]).len() > FRAME * 40);
    }
}
