//! The two JPEG codecs: the compressed data of baseline pictures, without the file's headers (`soc/jpeg.md`).
use crate::reg::Reg;
use crate::regs::jpeg::*;
use crate::scaler::{Format, Job, Scaler};
use crate::time::Micros;
use crate::{cache, mem, peripherals, TimedOut};

/// A Huffman table as in a file: how many codes have each length, 1 to 16 bits, and the values, shortest codes first.
#[derive(Clone, Copy, Debug)]
pub struct Huffman<'a> {
    pub counts: &'a [u8; 16],
    pub values: &'a [u8],
}

/// Tables of a picture, for luminance and for chrominance.
#[derive(Clone, Copy, Debug)]
pub struct Tables<'a> {
    /// Divisors in row order, not in the zigzag of the file
    pub quantiser: [[u8; 64]; 2],
    /// 16 values at most
    pub dc: [Huffman<'a>; 2],
    /// 256 values at most
    pub ac: [Huffman<'a>; 2],
}

/// Blocks of luminance in an MCU, across x down, and those of Cb and of Cr where it is not one. The numbers are the
/// codec's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Sampling {
    /// 4:4:4
    Y1x1 = 0x00,
    /// 4:2:2
    Y2x1 = 0x10,
    /// 4:2:0
    Y2x2 = 0x20,
    Y4x1 = 0x30,
    /// No colour
    Grey = 0x40,
    Y1x2 = 0x50,
    Y1x4 = 0x60,
    Y2x2C2x1 = 0x120,
    Y2x2C1x2 = 0x220,
    Y4x1C2x1 = 0x130,
    Y1x4C1x2 = 0x260,
}

impl Sampling {
    /// From the factors in a file's header: across and down, for luminance, and for Cb and Cr. `None` if the codec
    /// cannot do them.
    pub fn from_factors(luminance: (u8, u8), chrominance: (u8, u8)) -> Option<Sampling> {
        Some(match (luminance, chrominance) {
            ((1, 1), (1, 1)) => Sampling::Y1x1,
            ((2, 1), (1, 1)) => Sampling::Y2x1,
            ((2, 2), (1, 1)) => Sampling::Y2x2,
            ((4, 1), (1, 1)) => Sampling::Y4x1,
            ((1, 2), (1, 1)) => Sampling::Y1x2,
            ((1, 4), (1, 1)) => Sampling::Y1x4,
            ((2, 2), (2, 1)) => Sampling::Y2x2C2x1,
            ((2, 2), (1, 2)) => Sampling::Y2x2C1x2,
            ((4, 1), (2, 1)) => Sampling::Y4x1C2x1,
            ((1, 4), (1, 2)) => Sampling::Y1x4C1x2,
            _ => return None,
        })
    }
    /// Width and height of an MCU in pixels.
    pub const fn mcu(self) -> (usize, usize) {
        match self {
            Sampling::Y1x1 | Sampling::Grey => (8, 8),
            Sampling::Y2x1 => (16, 8),
            Sampling::Y2x2 | Sampling::Y2x2C2x1 | Sampling::Y2x2C1x2 => (16, 16),
            Sampling::Y4x1 | Sampling::Y4x1C2x1 => (32, 8),
            Sampling::Y1x2 => (8, 16),
            Sampling::Y1x4 | Sampling::Y1x4C1x2 => (8, 32),
        }
    }
}

/// A compressed picture, taken out of its file.
#[derive(Clone, Copy, Debug)]
pub struct Compressed<'a> {
    pub width: usize,
    pub height: usize,
    pub sampling: Sampling,
    pub tables: Tables<'a>,
    /// MCUs between restart markers, 0 for none
    pub restart: u16,
    /// What follows the header of the scan
    pub data: &'a [u8],
}

impl Compressed<'_> {
    /// Width of the pixels that come out: whole MCUs.
    pub fn stride(&self) -> usize {
        self.width.next_multiple_of(self.sampling.mcu().0)
    }
    /// Length of the memory that [`Codec::decompress`] needs for the lines on their way.
    pub fn ring_len(&self) -> usize {
        2 * HALF_LINES * self.stride()
    }
}

/// Greatest side of a picture
pub const MAX: usize = 0x1FF0;
/// Lines in a half of the ring of decompressed ones: the scaler takes them in parts of that size
const HALF_LINES: usize = 32;
const RING_OF_2_X_32: u32 = 1;

const COMPRESS: u32 = 1;
const DECOMPRESS: u32 = 2;
const PIXELS_GP420: u32 = 1 << 7;
/// The stock firmware sets it with each start
const START_TOO: u32 = 1 << 12;
const PIXELS_IN: u32 = 1 << 14;
const YUYV_OUT: u32 = 1 << 26 | 1 << 13;

const COMPRESSED: u32 = 1;
const DECOMPRESSED: u32 = 1 << 1;
const HALF_FULL: u32 = 1 << 2;
const PART_USED: u32 = 1 << 3;
const NO_ROOM: u32 = 1 << 6;
const ALL_FLAGS: u32 = 0x17F;
const STOP: u32 = 1 << 4;
const NOWHERE: u32 = 0xF850_0000;

/// A token of [`crate::Peripherals`] for a codec.
pub trait Token {
    const BASE: u32;
}
impl Token for peripherals::Codec0 {
    const BASE: u32 = CODEC0;
}
impl Token for peripherals::Codec1 {
    const BASE: u32 = CODEC1;
}

/// Why nothing came out of [`Codec::compress`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompressError {
    /// The memory for the compressed data is too small
    NoRoom,
    TimedOut,
}
impl From<TimedOut> for CompressError {
    fn from(_: TimedOut) -> CompressError {
        CompressError::TimedOut
    }
}

pub struct Codec {
    base: u32,
}

impl Codec {
    pub fn new<T: Token>(_token: T) -> Codec {
        let c = Codec { base: T::BASE };
        let _ = c.reset();
        c
    }
    fn reg(&self, r: Reg) -> Reg {
        r.step(1, self.base)
    }
    /// Stops whatever is under way, as the stock firmware does before and after each picture.
    fn reset(&self) -> Result<(), TimedOut> {
        self.reg(R_JPG_INT_CTRL).write(0);
        self.reg(R_JPG_PROGRESSIVE).write(0);
        self.reg(R_JPG_RESET).write(STOP);
        let stopped = self.reg(R_JPG_RESET).wait_clear(STOP, Micros::from_millis(50));
        self.reg(R_JPG_CTRL).write(0);
        self.reg(R_JPG_PROGRESSIVE).write(0);
        self.reg(R_JPG_RESET).write(3);
        self.reg(R_JPG_RESET).write(0);
        self.reg(R_JPG_INT_FLAG).write(ALL_FLAGS);
        stopped
    }
    fn set_up(&self, width: usize, height: usize, tables: &Tables, restart: u16) -> Result<(), TimedOut> {
        self.reset()?;
        self.reg(R_JPG_CTRL).write(0);
        self.reg(ENLARGE).write(0);
        self.reg(JPG_1210).write(1);
        self.reg(R_JPG_RESTART_MCU_NUM).write(restart as u32);
        for r in [
            R_JPG_VLC_ADDR,
            R_JPG_Y_FRAME_ADDR,
            R_JPG_U_FRAME_ADDR,
            R_JPG_V_FRAME_ADDR,
        ] {
            self.reg(r).write(NOWHERE);
        }
        self.reg(R_JPG_READ_CTRL).write(0);
        self.reg(R_JPG_VLC_TOTAL_LEN).write(0x3FF_FFFF);
        for (i, to) in [P_JPG_QUANT_LUM, P_JPG_QUANT_CHROM].into_iter().enumerate() {
            self.words(to, tables.quantiser[i].iter().copied(), 64);
        }
        for (i, to) in [P_JPG_DC_LUM, P_JPG_DC_CHROM].into_iter().enumerate() {
            self.huffman(to, &tables.dc[i]);
            self.words(to.step(1, 0x80), tables.dc[i].values.iter().copied(), 16);
        }
        let ac = [
            (P_JPG_AC_LUM, P_JPG_AC_LUM_HUFFVAL),
            (P_JPG_AC_CHROM, P_JPG_AC_CHROM_HUFFVAL),
        ];
        for (i, (codes, values)) in ac.into_iter().enumerate() {
            self.huffman(codes, &tables.ac[i]);
            self.words(values, tables.ac[i].values.iter().copied(), 256);
        }
        self.reg(R_JPG_HSIZE).write(width as u32);
        self.reg(R_JPG_VSIZE).write(height as u32);
        Ok(())
    }
    /// `n` words: the values, then zeros.
    fn words(&self, to: Reg, values: impl Iterator<Item = u8>, n: usize) {
        for (i, v) in values.chain(core::iter::repeat(0)).take(n).enumerate() {
            self.reg(to).step(i, 4).write(v as u32);
        }
    }
    fn huffman(&self, to: Reg, table: &Huffman) {
        for (i, (code, value)) in codes(table.counts).into_iter().enumerate() {
            self.reg(to).step(i, 4).write(code);
            self.reg(to).step(i + 16, 4).write(value);
        }
    }

    /// Decompresses a picture and gives it any size, `to_width` x `to_height` in `format`, in one go: `scaler` takes the
    /// lines as they come, so a picture of any size needs little memory. `ring` is [`Compressed::ring_len`] long.
    ///
    /// Damaged data gives a damaged picture: the codec tells of no error that we know. No more is written than `to`.
    ///
    /// # Panics
    /// If a slice does not have its length or start at a multiple of 16 bytes, or a side of the picture is 0 or more than
    /// [`MAX`].
    pub fn decompress(
        &mut self,
        picture: &Compressed,
        ring: &mut [u16],
        scaler: &mut Scaler,
        to: &mut [u16],
        (format, to_width, to_height): (Format, usize, usize),
    ) -> Result<(), TimedOut> {
        assert!((1..=MAX).contains(&picture.width) && (1..=MAX).contains(&picture.height));
        assert!(ring.len() == picture.ring_len() && (ring.as_ptr() as usize).is_multiple_of(16));
        let result = self.decompress_parts(picture, ring, scaler, to, (format, to_width, to_height));
        // Both have stopped when this returns, whatever happened
        scaler.stop();
        let stopped = self.reset();
        cache::invalidate(ring.as_ptr(), 2 * ring.len());
        cache::invalidate(to.as_ptr(), 2 * to.len());
        result.and(stopped)
    }
    fn decompress_parts(
        &self,
        picture: &Compressed,
        ring: &mut [u16],
        scaler: &Scaler,
        to: &mut [u16],
        (format, to_width, to_height): (Format, usize, usize),
    ) -> Result<(), TimedOut> {
        self.set_up(picture.width, picture.height, &picture.tables, picture.restart)?;
        let (stride, sampling) = (picture.stride(), picture.sampling as u32);
        self.reg(R_JPG_CTRL).write(sampling);
        self.reg(R_JPG_Y_FRAME_ADDR).write(mem::low_address(ring.as_ptr()));
        self.reg(R_JPG_U_FRAME_ADDR).write(0);
        self.reg(R_JPG_V_FRAME_ADDR).write(0);
        self.reg(R_JPG_RING_FIFO).write(0);
        self.reg(R_JPG_RING_FIFO).write(RING_OF_2_X_32);
        self.reg(R_JPG_INT_FLAG).write(HALF_FULL);
        self.reg(R_JPG_INT_CTRL).set(HALF_FULL);
        self.reg(R_JPG_VLC_TOTAL_LEN).write(picture.data.len() as u32);
        self.reg(R_JPG_VLC_ADDR).write(mem::low_address(picture.data.as_ptr()));
        let ctrl = YUYV_OUT | sampling;
        self.reg(R_JPG_CTRL).write(ctrl);
        let lines = picture.height.next_multiple_of(picture.sampling.mcu().1);
        self.reg(R_JPG_IMAGE_SIZE).write((2 * stride * lines) as u32);
        self.reg(JPG_23A0).write(0);
        self.reg(R_JPG_INT_FLAG).write(DECOMPRESSED);
        self.reg(R_JPG_INT_CTRL).set(DECOMPRESSED);
        cache::drain();
        self.reg(R_JPG_CTRL).write(ctrl | START_TOO | DECOMPRESS);

        let job = Job {
            from: Format::Yuyv,
            stride,
            width: picture.width,
            height: picture.height,
            in_parts: true,
            to: format,
            to_width,
            to_height,
        };
        // Lines that the scaler makes of one half, and the time for it: far more than needed
        let made = to_width * (to_height * HALF_LINES).div_ceil(picture.height).min(to_height);
        let limit = Micros(100_000 + (stride * HALF_LINES + made) as u64 / 8);
        for part in 0..picture.height.div_ceil(HALF_LINES) {
            self.reg(R_JPG_INT_FLAG).wait_set(HALF_FULL | DECOMPRESSED, limit)?;
            let half = &ring[part % 2 * HALF_LINES * stride..];
            match part {
                0 => scaler.start(&job, half.as_ptr(), to),
                _ => scaler.next(half.as_ptr()),
            }
            if scaler.wait_part(limit)? {
                return Ok(());
            }
            // The codec may fill this half again
            self.reg(R_JPG_INT_FLAG).write(HALF_FULL);
        }
        // All was given, and the scaler has not said that it is done
        Err(TimedOut)
    }

    /// Compresses a picture in [`Format::Gp420`], 4:2:0, both sides multiples of 16. Gives the length of the data in `to`,
    /// without an end marker.
    ///
    /// # Panics
    /// If `pixels` does not have its length, a slice does not start at a multiple of 16 bytes, or a side is 0, more than
    /// [`MAX`] or not a multiple of 16.
    pub fn compress(
        &mut self,
        pixels: &[u16],
        (width, height): (usize, usize),
        tables: &Tables,
        to: &mut [u8],
    ) -> Result<usize, CompressError> {
        for side in [width, height] {
            assert!((16..=MAX).contains(&side) && side.is_multiple_of(16));
        }
        assert!(pixels.len() == Format::Gp420.len(width, height));
        assert!((pixels.as_ptr() as usize).is_multiple_of(16) && (to.as_ptr() as usize).is_multiple_of(16));
        let result = self.compress_all(pixels, (width, height), tables, to);
        let stopped = self.reset();
        cache::invalidate(to.as_ptr(), to.len());
        let len = result?;
        stopped?;
        // Whether the block adds the end marker is a guess: the callers do
        let marker = to[..len].ends_with(&[0xFF, 0xD9]);
        Ok(if marker { len - 2 } else { len })
    }
    fn compress_all(
        &self,
        pixels: &[u16],
        (width, height): (usize, usize),
        tables: &Tables,
        to: &mut [u8],
    ) -> Result<usize, CompressError> {
        self.set_up(width, height, tables, 0)?;
        let ctrl = Sampling::Y2x2 as u32 | PIXELS_GP420;
        let bytes = 2 * pixels.len() as u32;
        self.reg(R_JPG_CTRL).write(ctrl);
        self.reg(R_JPG_Y_FRAME_ADDR).write(mem::low_address(pixels.as_ptr()));
        self.reg(R_JPG_U_FRAME_ADDR).write(0);
        self.reg(R_JPG_V_FRAME_ADDR).write(0);
        self.reg(R_JPG_READ_CTRL).write(1 << 31 | bytes);
        self.reg(R_JPG_INT_FLAG).write(PART_USED);
        self.reg(R_JPG_INT_CTRL).set(PART_USED);
        self.reg(R_JPG_VLC_ADDR).write(mem::low_address(to.as_ptr()));
        // Rounded down, so that the block never writes past the end
        let room = to.len().min(0x3FF_FFFF) & !15;
        self.reg(R_JPG_VLC_TOTAL_LEN).write(room as u32);
        self.reg(R_JPG_CTRL).write(ctrl | PIXELS_IN);
        self.reg(ENLARGE).write(0);
        self.reg(R_JPG_IMAGE_SIZE).write(bytes);
        self.reg(R_JPG_INT_CTRL).set(NO_ROOM | COMPRESSED);
        cache::drain();
        self.reg(R_JPG_CTRL).write(ctrl | PIXELS_IN | START_TOO | COMPRESS);
        let limit = Micros(200_000 + (width * height) as u64 / 4);
        self.reg(R_JPG_INT_FLAG).wait_set(COMPRESSED | NO_ROOM, limit)?;
        let len = self.reg(R_JPG_ENCODE_VLC_CNT).read() as usize;
        if self.reg(R_JPG_INT_FLAG).any(NO_ROOM) || len > room {
            return Err(CompressError::NoRoom);
        }
        Ok(len)
    }
}

/// For each length of a code less one: the first code, and where its values start.
fn codes(counts: &[u8; 16]) -> [(u32, u32); 16] {
    let (mut code, mut at) = (0, 0);
    counts.map(|n| {
        let first = (code, at);
        code = (code + n as u32) << 1;
        at += n as u32;
        first
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The usual table for the DC of luminance, as the stock firmware writes it.
    #[test]
    fn first_codes() {
        let c = codes(&[0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(c[..5], [(0, 0), (0, 0), (2, 1), (0xE, 6), (0x1E, 7)]);
        assert_eq!(c[15], (0xFF80, 12));
    }
}
