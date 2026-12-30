//! Frames in a file, among tags and damage. Not from the original.

use crate::Header;

/// What the bytes at hand begin with
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// A whole frame after `skip` bytes
    Frame { skip: usize, header: Header },
    /// No frame before this many bytes, which may be more than there are: a tag, or damage. Read on from there.
    Skip(usize),
    /// Nothing more to find, at the end of the file
    End,
}

/// Looks for the next frame in `data`, a part of a file, which should be 3 KiB or longer. `last`: the file ends with it. A frame counts if
/// another one of the same kind follows, or the end of the file, or a tag; or if it is like `known`, the one before it.
pub fn next(data: &[u8], last: bool, known: Option<&Header>) -> Next {
    if let Some(tag) = id3(data) {
        return Next::Skip(tag);
    }
    for (skip, four) in data.windows(4).enumerate() {
        let Some(header) = Header::new([four[0], four[1], four[2], four[3]]) else {
            continue;
        };
        let after = &data[skip..];
        let Some(after) = after.get(header.bytes..) else {
            // Cut: by the end of `data`, or of the file
            if last {
                continue;
            }
            return if skip == 0 { Next::Skip(1) } else { Next::Skip(skip) };
        };
        let follows = match after.first_chunk() {
            Some(four) => {
                Header::new(*four).is_some_and(|h| h.alike(&header))
                    || matches!(four, [b'T', b'A', b'G', _] | [b'I', b'D', b'3', _])
            }
            None => last,
        };
        if follows || known.is_some_and(|k| k.alike(&header) && skip == 0) {
            return Next::Frame { skip, header };
        }
        if after.len() < 4 && !last && skip > 0 {
            return Next::Skip(skip);
        }
    }
    if last {
        Next::End
    } else {
        Next::Skip(data.len().saturating_sub(3).max(1))
    }
}

/// The length of the ID3v2 tag that `data` begins with, in bytes
fn id3(data: &[u8]) -> Option<usize> {
    let [b'I', b'D', b'3', major, minor, flags, size @ ..] = data.first_chunk::<10>()? else {
        return None;
    };
    if *major == 0xFF || *minor == 0xFF || size.iter().any(|b| *b > 127) {
        return None;
    }
    let footer = if flags & 0x10 != 0 { 10 } else { 0 };
    Some(size.iter().fold(0, |v, b| v << 7 | *b as usize) + 10 + footer)
}

/// How long a file plays, and where its moments are
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Length {
    pub header: Header,
    /// How many frames the file says it has, in a first frame that is no sound: to be left out
    pub told: Option<u32>,
}

impl Length {
    /// From the file's first frame
    pub fn new(frame: &[u8]) -> Option<Length> {
        let header = Header::new(*frame.first_chunk()?)?;
        let number = |at: usize| Some(u32::from_be_bytes(*frame.get(at..)?.first_chunk()?));
        let xing = 4 + header.side();
        let told = match frame.get(xing..xing + 4) {
            // Without a count: 0
            Some(b"Xing" | b"Info") if number(xing + 4)? & 1 != 0 => number(xing + 8),
            Some(b"Xing" | b"Info") => Some(0),
            _ if frame.get(36..40) == Some(b"VBRI") => number(50),
            _ => None,
        };
        Some(Length { header, told })
    }
    /// Seconds of `bytes`, from the first frame to the end of the file. Without a count this takes the first frame's bit rate for all.
    pub fn seconds(&self, bytes: u32) -> u32 {
        match self.told {
            Some(frames) if frames > 0 => {
                (frames as u64 * self.header.samples() as u64 / self.header.sample_rate as u64) as u32
            }
            _ => (bytes as u64 * 8 / self.header.bit_rate as u64) as u32,
        }
    }
}
