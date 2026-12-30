//! Decodes MP3: MPEG-1, 2 and 2.5 audio, layer 3, mono and stereo, without floating point.
//!
//! This is pvmp3, the decoder that PacketVideo wrote for ARM processors and that Android used, turned into safe Rust. It gives the same
//! samples, but for the changes that README.md lists. A damaged file never makes it panic: it gives silence or noise.
//!
//! A [`Decoder`] takes one frame at a time. [`next`] finds the frames in a part of a file, and [`Length`] tells how long it plays.
//!
//! Copyright (C) 1998-2009 PacketVideo. Copyright (c) 2005-2008, The Android Open Source Project. Licensed under the Apache License, Version
//! 2.0: see NOTICE. This file and the others in this folder are changed from the original: see README.md.
#![no_std]
#![forbid(unsafe_code)]
// The constants are as the original writes them
#![allow(clippy::excessive_precision, clippy::approx_constant)]

mod bits;
mod file;
mod fixed;
mod huffman;
mod requantize;
mod side;
mod stereo;
mod synthesis;
mod tables;
mod transform;

use bits::{Reservoir, Side};
pub use file::{Length, Next, next};
use fixed::{Q, ZERO};
use side::{Granule, Info, Scales};

/// Frequency lines, or samples, of a granule
const LINES: usize = 576;

/// The first 4 bytes of a frame
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// 0: MPEG-1, 1: MPEG-2, 2: MPEG-2.5
    version: u8,
    /// Of the version's three
    rate: u8,
    mode_extension: u8,
    joint: bool,
    checked: bool,
    pub channels: u8,
    /// Bits a second
    pub bit_rate: u32,
    /// Samples a second
    pub sample_rate: u32,
    /// The whole frame, in bytes: 24 to 1441
    pub bytes: usize,
}

/// The longest frame, in bytes
pub const LONGEST: usize = 1441;

impl Header {
    /// `None`: this is no frame of layer 3, or one of a free bit rate, which cannot be decoded.
    pub fn new(bytes: [u8; 4]) -> Option<Header> {
        let word = u32::from_be_bytes(bytes);
        let bits = |from: u32, n: u32| word >> from & ((1 << n) - 1);
        let version = match bits(19, 2) {
            3 => 0,
            2 => 1,
            0 => 2,
            _ => return None,
        };
        let (rate, bit_rate) = (bits(10, 2), bits(12, 4) as usize);
        if bits(21, 11) != 0x7FF || bits(17, 2) != 1 || rate == 3 || bit_rate == 0 || bit_rate == 15 {
            return None;
        }
        let bit_rate = 1000
            * if version == 0 {
                [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320][bit_rate]
            } else {
                [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][bit_rate]
            };
        let sample_rate = [44100, 48000, 32000][rate as usize] >> version;
        Some(Header {
            version,
            rate: rate as u8,
            mode_extension: bits(4, 2) as u8,
            joint: bits(6, 2) == 1,
            checked: bits(16, 1) == 0,
            channels: if bits(6, 2) == 3 { 1 } else { 2 },
            bit_rate,
            sample_rate,
            bytes: (if version == 0 { 144 } else { 72 } * bit_rate / sample_rate + bits(9, 1)) as usize,
        })
    }
    /// Of each channel
    pub fn samples(&self) -> usize {
        if self.version == 0 { 1152 } else { 576 }
    }
    /// The two may follow each other in one file.
    pub fn alike(&self, other: &Header) -> bool {
        (self.version, self.rate, self.channels) == (other.version, other.rate, other.channels)
    }
    /// The side information, in bytes
    fn side(&self) -> usize {
        match (self.version, self.channels) {
            (0, 1) => 17,
            (0, _) => 32,
            (_, 1) => 9,
            _ => 17,
        }
    }
    /// In `tables::BANDS`
    fn table(&self) -> usize {
        (self.version * 3 + self.rate) as usize
    }
    fn intensity(&self) -> bool {
        self.joint && self.mode_extension & 1 != 0
    }
    fn middle_and_side(&self) -> bool {
        self.joint && self.mode_extension & 2 != 0
    }
    /// How many bands of a granule of short blocks are long
    fn long_bands(&self, g: &Granule) -> usize {
        match (g.mixed, self.version) {
            (false, _) => 0,
            (_, 0) => 8,
            _ => 6,
        }
    }
    /// The same in subbands of the filter. At 8 kHz the bands are twice as wide.
    fn long_subbands(&self, g: &Granule) -> usize {
        match (g.mixed, self.table()) {
            (false, _) => 0,
            (_, 8) => 4,
            _ => 2,
        }
    }
}

struct Channel {
    lines: [Q; LINES],
    /// The second halves of the last granule's transforms
    overlap: [Q; LINES],
    filter: [Q; synthesis::MEMORY],
    /// How many lines may be other than 0
    used: usize,
    scales: Scales,
}

/// 27 KiB: a `static`, or on the heap
pub struct Decoder {
    channels: [Channel; 2],
    main: Reservoir,
    /// Where the next frame's main data will begin, in the bytes put into `main`
    start: i32,
}

/// What a frame gave
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decoded {
    Sound,
    /// The frame needs bytes of others before it, that did not come: at the start, after a jump in the file, or where it is damaged
    Silence,
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    pub const fn new() -> Self {
        const NEW: Channel = Channel {
            lines: [ZERO; LINES],
            overlap: [ZERO; LINES],
            filter: [ZERO; synthesis::MEMORY],
            used: 0,
            scales: Scales::new(),
        };
        Decoder {
            channels: [NEW; 2],
            main: Reservoir::new(),
            start: 0,
        }
    }
    /// Before a frame that does not follow the last one
    pub fn reset(&mut self) {
        for channel in &mut self.channels {
            channel.overlap.fill(ZERO);
            channel.filter.fill(ZERO);
            channel.scales = Scales::new();
        }
        self.main.clear();
        self.start = 0;
    }

    /// Decodes a whole frame, which begins with its header. `out` gets `samples()` for each channel, left and right in turn; what does not
    /// fit is left out. `None`: this is no frame, or it is cut or damaged; `out` is as it was.
    pub fn frame(&mut self, frame: &[u8], out: &mut [i16]) -> Option<Decoded> {
        let header = Header::new(*frame.first_chunk()?)?;
        let frame = frame.get(..header.bytes)?;
        let begin = if header.checked { 6 } else { 4 };
        let (side, main) = frame.get(begin..)?.split_at_checked(header.side())?;
        let mut info = Info::read(&mut Side { data: side, at: 0 }, &header)?;

        self.main.fill(main);
        const RING: i32 = 8192;
        let end = self.main.at.div_ceil(8) as i32;
        self.main.at = end as u32 * 8;
        let gap = self.start - info.back as i32 - end;
        if end > RING {
            self.start -= RING;
            self.main.at -= RING as u32 * 8;
        }
        self.start += main.len() as i32;
        if gap >= 0 {
            self.main.skip(gap as u32 * 8);
        } else {
            for channel in &mut self.channels {
                channel.filter[LINES..].fill(ZERO);
            }
        }

        let channels = header.channels as usize;
        let granules = header.samples() / LINES;
        // Only a second granule takes scale factors over from the first
        let mut shared = [0; 2];
        for (granule, out) in info.granules[..granules]
            .iter_mut()
            .zip(out.chunks_mut(LINES * channels))
        {
            if gap >= 0 {
                self.spectrum(&header, granule, core::mem::replace(&mut shared, info.shared));
            } else {
                for channel in &mut self.channels {
                    channel.lines.fill(ZERO);
                    channel.used = LINES - 1;
                }
            }
            for (i, (channel, g)) in self.channels.iter_mut().zip(granule).take(channels).enumerate() {
                let used = requantize::subbands(requantize::reorder(&mut channel.lines, g, channel.used, &header));
                requantize::alias_reduction(&mut channel.lines, g, used, &header);
                transform::subbands(
                    &mut channel.lines,
                    &mut channel.overlap,
                    g.block,
                    header.long_subbands(g),
                    used,
                );
                synthesis::polyphase(
                    &channel.lines,
                    &mut channel.filter,
                    out.get_mut(i..).unwrap_or(&mut []),
                    channels,
                );
            }
        }
        Some(if gap >= 0 { Decoded::Sound } else { Decoded::Silence })
    }

    /// Reads a granule's lines from the main data, for all channels.
    fn spectrum(&mut self, header: &Header, granule: &mut [Granule; 2], shared: [u32; 2]) {
        let mut illegal = [0; 40];
        for (i, (channel, g)) in self
            .channels
            .iter_mut()
            .zip(&mut *granule)
            .take(header.channels as usize)
            .enumerate()
        {
            let start = self.main.at;
            if header.version == 0 {
                channel.scales.read_mpeg1(g, shared[i], &mut self.main);
            } else {
                channel.scales.read_mpeg2(
                    g,
                    i == 1 && header.mode_extension & 1 != 0,
                    &mut self.main,
                    &mut illegal,
                );
            }
            channel.used = huffman::read(&mut channel.lines, g, start, header, &mut self.main);
            requantize::requantize(&mut channel.lines, &channel.scales, g, channel.used, header);
        }
        if header.channels == 2 {
            let [left, right] = &mut self.channels;
            let used = left.used.max(right.used);
            (left.used, right.used) = (used, used);
            let (left, right, scales) = (&mut left.lines, &mut right.lines, &mut right.scales);
            let fine = granule[1].scale_sizes & 1 == 0;
            stereo::Stereo {
                left,
                right,
                header,
                scales,
                illegal: &mut illegal,
                fine,
            }
            .undo(&granule[0], used);
        }
    }
}
