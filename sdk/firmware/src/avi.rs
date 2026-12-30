//! Videos as the stock firmware makes them: AVI files with Motion JPEG and 16-bit sound, one channel.
//!
//! The header has a fixed size. It is written once at the start, to keep its place, and again at the end, when the
//! numbers are known.
use crate::board::FileError;
use alloc::vec::Vec;

/// Sound samples a second
pub const RATE: u32 = 16_000;
/// Where the first block starts; the rest of the header is filled up
const START: usize = 512;
/// The index counts from the word `movi`
const MOVI: usize = START - 4;
/// Whole blocks of the card go to it in pieces of this size, and faster so
const PIECE: usize = 32 << 10;

/// The file to be.
pub trait Sink {
    fn write(&mut self, data: &[u8]) -> Result<(), FileError>;
    /// Writes over the beginning. Nothing follows it.
    fn rewrite_start(&mut self, data: &[u8]) -> Result<(), FileError>;
}

const PICTURE: &[u8; 4] = b"00dc";
const SOUND: &[u8; 4] = b"01wb";

struct Block {
    sound: bool,
    at: u32,
    len: u32,
}

pub struct Avi<S> {
    sink: S,
    waiting: Vec<u8>,
    /// Bytes so far, written or waiting
    len: usize,
    width: u32,
    height: u32,
    index: Vec<Block>,
    samples: u32,
}

impl<S: Sink> Avi<S> {
    pub fn new(sink: S, (width, height): (usize, usize)) -> Result<Avi<S>, FileError> {
        let mut avi = Avi {
            sink,
            waiting: Vec::with_capacity(4 * PIECE),
            len: 0,
            width: width as u32,
            height: height as u32,
            index: Vec::new(),
            samples: 0,
        };
        let header = avi.header(0);
        avi.put(&header)?;
        Ok(avi)
    }
    /// Bytes of the file, without its end.
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }
    /// How long the sound is: the clock of the video.
    pub fn millis(&self) -> u32 {
        self.samples / (RATE / 1000)
    }
    /// A JPEG file.
    pub fn picture(&mut self, jpeg: &[u8]) -> Result<(), FileError> {
        self.block(false, jpeg)
    }
    pub fn sound(&mut self, samples: &[i16]) -> Result<(), FileError> {
        self.samples += samples.len() as u32;
        // SAFETY: numbers without gaps, read as bytes; the chip and all that read these files are little endian
        let bytes = unsafe { core::slice::from_raw_parts(samples.as_ptr().cast(), 2 * samples.len()) };
        self.block(true, bytes)
    }
    /// The index, and the header again with all its numbers.
    pub fn finish(mut self) -> Result<S, FileError> {
        let end = self.len;
        let index = core::mem::take(&mut self.index);
        self.put(b"idx1")?;
        self.put(&(16 * index.len() as u32).to_le_bytes())?;
        for b in &index {
            const KEY_FRAME: u32 = 0x10;
            let mut entry = [0; 16];
            entry[..4].copy_from_slice(if b.sound { SOUND } else { PICTURE });
            for (to, v) in entry[4..]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip([KEY_FRAME, b.at, b.len])
            {
                to.copy_from_slice(&v.to_le_bytes());
            }
            self.put(&entry)?;
        }
        self.index = index;
        self.sink.write(&self.waiting)?;
        let header = self.header(end);
        self.sink.rewrite_start(&header)?;
        Ok(self.sink)
    }

    fn block(&mut self, sound: bool, data: &[u8]) -> Result<(), FileError> {
        self.index.push(Block {
            sound,
            at: (self.len - MOVI) as u32,
            len: data.len() as u32,
        });
        self.put(if sound { SOUND } else { PICTURE })?;
        self.put(&(data.len() as u32).to_le_bytes())?;
        self.put(data)?;
        // Blocks start at even places
        self.put(&[0][..data.len() % 2])
    }
    fn put(&mut self, data: &[u8]) -> Result<(), FileError> {
        self.len += data.len();
        self.waiting.extend_from_slice(data);
        let whole = self.waiting.len() / PIECE * PIECE;
        if whole > 0 {
            self.sink.write(&self.waiting[..whole])?;
            self.waiting.drain(..whole);
        }
        Ok(())
    }

    /// `end`: where the blocks end; 0 while that is not known.
    fn header(&self, end: usize) -> Vec<u8> {
        let count = |sound| self.index.iter().filter(move |b| b.sound == sound);
        let (pictures, largest) = (
            count(false).count() as u32,
            self.index.iter().map(|b| b.len).max().unwrap_or(0),
        );
        // Pictures in 1000 seconds. They may have come slower than they should; the sound tells the time
        let rate = match self.millis() {
            0 => 30_000,
            ms => ((pictures as u64 * 1_000_000 / ms as u64) as u32).max(1000),
        };
        let mut h = Header(Vec::with_capacity(START));
        let riff = h.open(b"RIFF", b"AVI ");
        let hdrl = h.open(b"LIST", b"hdrl");
        h.chunk(
            b"avih",
            &[
                1_000_000_000 / rate,
                0,
                0,
                // An index; the blocks are in the order of time
                0x10 | 0x100,
                pictures,
                0,
                2,
                largest,
                self.width,
                self.height,
                0,
                0,
                0,
                0,
            ],
        );
        let video = h.open(b"LIST", b"strl");
        let size = self.width | self.height << 16;
        h.chunk(
            b"strh",
            &[
                word(b"vids"),
                word(b"MJPG"),
                0,
                0,
                0,
                1000,
                rate,
                0,
                pictures,
                largest,
                !0,
                0,
                0,
                size,
            ],
        );
        h.chunk(
            b"strf",
            &[
                40,
                self.width,
                self.height,
                24 << 16 | 1,
                word(b"MJPG"),
                3 * self.width * self.height,
                0,
                0,
                0,
                0,
            ],
        );
        h.close(video);
        let sound = h.open(b"LIST", b"strl");
        h.chunk(
            b"strh",
            &[
                word(b"auds"),
                0,
                0,
                0,
                0,
                1,
                RATE,
                0,
                self.samples,
                2 * RATE,
                !0,
                2,
                0,
                0,
            ],
        );
        // PCM, one channel; bytes a second; 2 bytes and 16 bits a sample
        h.chunk(b"strf", &[1 << 16 | 1, RATE, 2 * RATE, 16 << 16 | 2]);
        h.close(sound);
        h.close(hdrl);
        // Nothing, up to `LIST`, its length and `movi`
        let nothing = START - 12 - h.0.len() - 8;
        h.words(&[word(b"JUNK"), nothing as u32]);
        h.0.resize(START - 12, 0);
        let end = end.max(START);
        h.words(&[word(b"LIST"), (end - MOVI) as u32, word(b"movi")]);
        let all = if self.index.is_empty() {
            end
        } else {
            end + 8 + 16 * self.index.len()
        };
        h.0[riff + 4..riff + 8].copy_from_slice(&(all as u32 - 8).to_le_bytes());
        h.0
    }
}

const fn word(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}
struct Header(Vec<u8>);
impl Header {
    fn words(&mut self, words: &[u32]) {
        self.0.extend(words.iter().flat_map(|w| w.to_le_bytes()));
    }
    fn chunk(&mut self, name: &[u8; 4], words: &[u32]) {
        self.words(&[word(name), 4 * words.len() as u32]);
        self.words(words);
    }
    /// A list; gives its place for [`Header::close`].
    fn open(&mut self, kind: &[u8; 4], name: &[u8; 4]) -> usize {
        self.words(&[word(kind), 0, word(name)]);
        self.0.len() - 12
    }
    fn close(&mut self, at: usize) {
        let len = (self.0.len() - at - 8) as u32;
        self.0[at + 4..at + 8].copy_from_slice(&len.to_le_bytes());
    }
}

/// The JPEG quality for the next picture, after one of `len` bytes: the card must take 30 of them in a second.
pub fn next_quality(quality: u8, len: usize) -> u8 {
    const MOST: usize = 52 << 10;
    const LEAST: usize = 36 << 10;
    match len {
        MOST.. => quality.saturating_sub(4).max(24),
        0..LEAST => (quality + 1).min(80),
        _ => quality,
    }
}
pub const FIRST_QUALITY: u8 = 60;

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[derive(Default)]
    struct Memory(Vec<u8>, Vec<usize>);
    impl Sink for Memory {
        fn write(&mut self, data: &[u8]) -> Result<(), FileError> {
            self.0.extend_from_slice(data);
            self.1.push(data.len());
            Ok(())
        }
        fn rewrite_start(&mut self, data: &[u8]) -> Result<(), FileError> {
            self.0[..data.len()].copy_from_slice(data);
            Ok(())
        }
    }
    fn number(d: &[u8], at: usize) -> usize {
        u32::from_le_bytes(d[at..at + 4].try_into().unwrap()) as usize
    }
    /// Names and places of the blocks in a list, which must fill it
    fn blocks(d: &[u8], mut at: usize, end: usize) -> Vec<(&[u8], usize)> {
        let mut all = vec![];
        while at < end {
            all.push((&d[at..at + 4], at + 8));
            at += 8 + number(d, at + 4).next_multiple_of(2);
        }
        assert_eq!(at, end);
        all
    }

    #[test]
    fn a_whole_file() {
        let mut avi = Avi::new(Memory::default(), (960, 720)).unwrap();
        // Two seconds, with 15 pictures in each
        for i in 0..30 {
            avi.picture(&vec![i; 20_001 + i as usize]).unwrap();
            if i % 15 == 14 {
                avi.sound(&[-2; 16_000]).unwrap();
            }
        }
        let Memory(d, pieces) = avi.finish().unwrap();
        assert!(pieces[..pieces.len() - 1].iter().all(|n| n % PIECE == 0));
        assert_eq!(
            (&d[..4], number(&d, 4) + 8, &d[8..12]),
            (&b"RIFF"[..], d.len(), &b"AVI "[..])
        );
        let top = blocks(&d, 12, d.len());
        let names: Vec<_> = top.iter().map(|b| b.0).collect();
        assert_eq!(names, [&b"LIST"[..], b"JUNK", b"LIST", b"idx1"]);
        let (movi, index) = (top[2].1, top[3].1);
        assert_eq!((movi, &d[movi..movi + 4]), (MOVI, &b"movi"[..]));
        let inside = blocks(&d, movi + 4, index - 8);
        assert_eq!(inside.len(), 32);
        for (i, (name, at)) in inside.iter().enumerate() {
            let e = index + 16 * i;
            assert_eq!(&d[e..e + 4], *name);
            assert_eq!(
                (movi + number(&d, e + 8) + 8, number(&d, e + 12)),
                (*at, number(&d, at - 4))
            );
        }
        // 15 pictures a second
        let header = blocks(&d, top[0].1 + 4, top[1].1 - 8);
        assert_eq!((number(&d, header[0].1), number(&d, header[0].1 + 16)), (66_666, 30));
        let strh = header[1].1 + 12;
        assert_eq!((number(&d, strh + 20), number(&d, strh + 24)), (1000, 15_000));
    }
    #[test]
    fn a_file_that_was_cut_off_has_a_header_of_the_same_size() {
        let avi = Avi::new(Memory::default(), (960, 720)).unwrap();
        assert_eq!((avi.waiting.len(), avi.len()), (START, START));
    }
    #[test]
    fn the_quality_settles() {
        // A picture whose file grows with the quality
        for size in [300, 700, 2000] {
            let q = (0..100).fold(FIRST_QUALITY, |q, _| next_quality(q, size * q as usize));
            assert!(
                (24..=80).contains(&q) && (q == 24 || size * q as usize <= 56 << 10),
                "{q}"
            );
        }
    }
}
