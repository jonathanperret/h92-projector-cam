//! Pictures in memory, of any size, and JPEG files, which the chip's codecs and scaler make and read.
//!
//! ```ignore
//! let photo = h.images.decode_jpeg_to(&file, 320, 240)?;
//! h.screen.draw_image(&photo, h.screen.bounding_box());
//! let file = h.images.encode_jpeg(&photo, 85)?;
//! ```
mod file;

use crate::screen::{raw, Screen};
use crate::TimedOut;
use alloc::vec::Vec;
use core::convert::Infallible;
use embedded_graphics::pixelcolor::raw::RawU16;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use gpcv2247f::jpeg::{Codec, CompressError, MAX};
use gpcv2247f::peripherals;
use gpcv2247f::scaler::{Format, Scaler};

/// Why a JPEG file was not read or made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not a JPEG file, or one cut off before its picture, or with a header that makes no sense
    NotAJpeg,
    /// A progressive, lossless or arithmetic-coded file, or one with 12 bits a colour: the codec does the baseline kind
    NotBaseline,
    /// Neither grey nor Y, Cb and Cr: a CMYK file, for example
    Colours,
    /// Colour in a resolution that the codec does not know, or in several scans, or with tables of its own for Cr
    Layout,
    /// A side is 0, or larger than the codec can do
    Size,
    /// The heap has not that much room
    NoMemory,
    TimedOut,
}
impl From<TimedOut> for Error {
    fn from(_: TimedOut) -> Error {
        Error::TimedOut
    }
}

/// The chip's blocks work on memory that starts at such a border.
#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct Block([u16; 32]);

/// Memory for pixels, at an address that every block of the chip can use.
pub(crate) struct Pixels {
    blocks: Vec<Block>,
    len: usize,
}
impl Pixels {
    /// `len` zeros.
    pub fn new(len: usize) -> Result<Pixels, Error> {
        let mut blocks = Vec::new();
        let n = len.div_ceil(32);
        blocks.try_reserve_exact(n).map_err(|_| Error::NoMemory)?;
        blocks.resize(n, Block([0; 32]));
        Ok(Pixels { blocks, len })
    }
    pub fn as_slice(&self) -> &[u16] {
        // SAFETY: the blocks are arrays of these numbers without gaps, `len` of them at least
        unsafe { core::slice::from_raw_parts(self.blocks.as_ptr().cast(), self.len) }
    }
    pub fn as_mut_slice(&mut self) -> &mut [u16] {
        // SAFETY: the same
        unsafe { core::slice::from_raw_parts_mut(self.blocks.as_mut_ptr().cast(), self.len) }
    }
    /// The same memory as bytes.
    pub fn as_mut_bytes(&mut self) -> &mut [u8] {
        // SAFETY: the same, twice as many
        unsafe { core::slice::from_raw_parts_mut(self.blocks.as_mut_ptr().cast(), 2 * self.len) }
    }
}

/// A picture of 16 bits a pixel, in rows from the top left corner. `embedded-graphics` can draw on it.
pub struct Image {
    pixels: Pixels,
    width: usize,
    height: usize,
}

impl Image {
    /// A black picture.
    pub fn new(width: usize, height: usize) -> Result<Image, Error> {
        if !(1..=MAX).contains(&width) || !(1..=MAX).contains(&height) {
            return Err(Error::Size);
        }
        Ok(Image {
            pixels: Pixels::new(width * height)?,
            width,
            height,
        })
    }
    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }
    /// The pixels, RGB565: (x, y) is at `y * width + x`.
    pub fn pixels(&self) -> &[u16] {
        self.pixels.as_slice()
    }
    pub fn pixels_mut(&mut self) -> &mut [u16] {
        self.pixels.as_mut_slice()
    }
    pub(crate) fn into_pixels(self) -> Pixels {
        self.pixels
    }
    /// The largest area of this picture's proportions that fits in the middle of `area`.
    pub fn fit(&self, area: Rectangle) -> Rectangle {
        let (w, h) = fit(
            self.width,
            self.height,
            area.size.width as usize,
            area.size.height as usize,
        );
        Rectangle::with_center(area.center(), Size::new(w as u32, h as u32))
    }
}

/// The largest size of the proportions `width` to `height` in `most_width` x `most_height`.
pub fn fit(width: usize, height: usize, most_width: usize, most_height: usize) -> (usize, usize) {
    if width * most_height > height * most_width {
        (most_width, (height * most_width / width).max(1))
    } else {
        ((width * most_height / height).max(1), most_height)
    }
}

impl OriginDimensions for Image {
    fn size(&self) -> Size {
        Size::new(self.width as u32, self.height as u32)
    }
}
impl DrawTarget for Image {
    type Color = Rgb565;
    type Error = Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb565>>>(&mut self, pixels: I) -> Result<(), Infallible> {
        let (width, area) = (self.width, self.bounding_box());
        let to = self.pixels_mut();
        for Pixel(p, c) in pixels {
            if area.contains(p) {
                to[p.y as usize * width + p.x as usize] = raw(c);
            }
        }
        Ok(())
    }
    fn fill_solid(&mut self, area: &Rectangle, colour: Rgb565) -> Result<(), Infallible> {
        let area = area.intersection(&self.bounding_box());
        let width = self.width;
        for row in self
            .pixels_mut()
            .chunks_exact_mut(width)
            .skip(area.top_left.y as usize)
            .take(area.size.height as usize)
        {
            row[area.top_left.x as usize..][..area.size.width as usize].fill(raw(colour));
        }
        Ok(())
    }
}

/// The blocks that work on pictures. In `h.images`.
pub struct Images {
    codec: Codec,
    scaler: Scaler,
}

impl Images {
    pub(crate) fn new(codec: peripherals::Codec1, scaler: peripherals::Scaler0) -> Images {
        Images {
            codec: Codec::new(codec),
            scaler: Scaler::new(scaler),
        }
    }
    /// Reads a baseline JPEG file, in its own size. It takes 2 bytes of the heap for each pixel, and 128 for each pixel
    /// of a line while it works.
    pub fn decode_jpeg(&mut self, file: &[u8]) -> Result<Image, Error> {
        let (width, height) = jpeg_size(file)?;
        self.decode_jpeg_to(file, width, height)
    }
    /// Reads a baseline JPEG file and gives the picture the size `width` x `height`, whatever its own: a photo of any
    /// size can so be made small enough for the memory. [`jpeg_size`] and [`fit`] give a size of its proportions.
    pub fn decode_jpeg_to(&mut self, file: &[u8], width: usize, height: usize) -> Result<Image, Error> {
        let picture = file::parse(file)?;
        let mut image = Image::new(width, height)?;
        let mut ring = Pixels::new(picture.ring_len())?;
        let size = (Format::Rgb565, width, height);
        self.codec.decompress(
            &picture,
            ring.as_mut_slice(),
            &mut self.scaler,
            image.pixels_mut(),
            size,
        )?;
        Ok(image)
    }
    /// Makes a JPEG file, 4:2:0. `quality` goes from 1 to 100, and 85 is a good choice.
    pub fn encode_jpeg(&mut self, image: &Image, quality: u8) -> Result<Vec<u8>, Error> {
        let (width, height) = (image.width.next_multiple_of(16), image.height.next_multiple_of(16));
        let mut pixels = Pixels::new(Format::Gp420.len(width, height))?;
        to_gp420(image, width, pixels.as_mut_bytes());
        compress(&mut self.codec, &pixels, (image.width, image.height), quality)
    }
    /// The picture in another size, made by the chip's scaler, which wants it as 4:2:0 first: 1.5 bytes of the heap for each
    /// pixel while it works. [`Screen::draw_image`] needs none of this.
    pub fn scale(&mut self, image: &Image, width: usize, height: usize) -> Result<Image, Error> {
        let mut to = Image::new(width, height)?;
        // Of an odd side, the last pixels count twice
        let (from_width, from_height) = (image.width.next_multiple_of(2), image.height.next_multiple_of(2));
        let mut from = Pixels::new(Format::Gp420.len(from_width, from_height))?;
        to_gp420(image, from_width, from.as_mut_bytes());
        self.scaler.scale(
            (from.as_slice(), Format::Gp420, from_width, from_height),
            (to.pixels_mut(), Format::Rgb565, width, height),
        )?;
        Ok(to)
    }
}

/// Width and height of a JPEG file, without reading its picture.
pub fn jpeg_size(file: &[u8]) -> Result<(usize, usize), Error> {
    file::parse(file).map(|p| (p.width, p.height))
}

/// A file of `width` x `height` from pixels in `Gp420`, whose sides are those rounded up to multiples of 16.
pub(crate) fn compress(
    codec: &mut Codec,
    pixels: &Pixels,
    (width, height): (usize, usize),
    quality: u8,
) -> Result<Vec<u8>, Error> {
    let all = (width.next_multiple_of(16), height.next_multiple_of(16));
    let quantiser = file::quantiser(quality);
    // Enough for most pictures; as many bytes as the pixels have, and more, if not
    for room in [all.0 * all.1 / 2 + 2048, 2 * all.0 * all.1 + 4096] {
        let mut data = Pixels::new(room / 2)?;
        let data = data.as_mut_bytes();
        match codec.compress(pixels.as_slice(), all, &file::tables(&quantiser), data) {
            Ok(len) => return file::write(width, height, &quantiser, &data[..len]),
            Err(CompressError::NoRoom) => {}
            Err(CompressError::TimedOut) => return Err(Error::TimedOut),
        }
    }
    Err(Error::NoMemory)
}

/// The pixels in `Gp420`, `width` to a line; the last ones are repeated up to the borders.
fn to_gp420(image: &Image, width: usize, to: &mut [u8]) {
    let from = image.pixels();
    for (pair, out) in to.chunks_exact_mut(3 * width).enumerate() {
        let (first, rest) = out.split_at_mut(width);
        let (colours, second) = rest.split_at_mut(width);
        let row = |y: usize| &from[y.min(image.height - 1) * image.width..][..image.width];
        let rows = [row(2 * pair), row(2 * pair + 1)];
        for x in (0..width).step_by(2) {
            let mut sum = [0; 3];
            for (row, y) in rows.into_iter().zip([&mut *first, &mut *second]) {
                for x in [x, x + 1] {
                    let c = rgb(row[x.min(image.width - 1)]);
                    y[x] = luminance(c);
                    for (s, c) in sum.iter_mut().zip(c) {
                        *s += c;
                    }
                }
            }
            colours[x..x + 2].copy_from_slice(&chrominance(sum));
        }
    }
}

fn rgb(p: u16) -> [i32; 3] {
    let (r, g, b) = (p as i32 >> 11, p as i32 >> 5 & 63, p as i32 & 31);
    [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]
}
/// As in JPEG files (JFIF), from 0 to 255.
fn luminance([r, g, b]: [i32; 3]) -> u8 {
    ((77 * r + 150 * g + 29 * b + 128) >> 8) as u8
}
/// Cb and Cr of the mean of four pixels, from their sum.
fn chrominance([r, g, b]: [i32; 3]) -> [u8; 2] {
    let c = |v: i32| ((v + (128 << 10) + 512) >> 10).clamp(0, 255) as u8;
    [c(-43 * r - 85 * g + 128 * b), c(128 * r - 107 * g - 21 * b)]
}

impl Screen {
    /// Draws a picture in `area`, in the size of the area: [`Image::fit`] gives one with the right proportions. Parts
    /// outside the screen are left out. Each pixel is the nearest of the picture.
    pub fn draw_image(&mut self, image: &Image, area: Rectangle) {
        let seen = area.intersection(&self.bounding_box());
        if seen.is_zero_sized() {
            return;
        }
        // Pixels of the picture for one of the screen, 16.16
        let step_x = ((image.width << 16) / area.size.width as usize) as u32;
        let step_y = ((image.height << 16) / area.size.height as usize) as u32;
        let (from, frame) = (image.pixels(), self.frame());
        for x in seen.columns() {
            let at_x = ((x - area.top_left.x) as u32 * step_x + step_x / 2) >> 16;
            for y in seen.rows() {
                let at_y = ((y - area.top_left.y) as u32 * step_y + step_y / 2) >> 16;
                frame.set(x, y, from[at_y as usize * image.width + at_x as usize]);
            }
        }
    }
}

/// `embedded-graphics`' colour of a pixel.
pub fn colour(pixel: u16) -> Rgb565 {
    RawU16::new(pixel).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn proportions() {
        assert_eq!(fit(1280, 720, 320, 240), (320, 180));
        assert_eq!(fit(600, 800, 320, 240), (180, 240));
        assert_eq!(fit(8000, 1, 320, 240), (320, 1));
    }
    #[test]
    fn colours_of_gp420() {
        // 3 x 3: green, and a red corner at the bottom right that fills the borders
        let mut i = Image::new(3, 3).unwrap();
        i.pixels_mut().fill(0x07E0);
        i.pixels_mut()[8] = 0xF800;
        let mut out = vec![0; 16 * 16 * 3 / 2];
        to_gp420(&i, 16, &mut out);
        let green = [150, 43, 21];
        let near = |a: &[u8], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1);
        assert!(near(&[out[0], out[16], out[17]], green), "{:?}", &out[..18]);
        // Line 2, whose last two pixels and all below are red
        let red = &out[48..];
        assert!(
            near(&[red[4], red[16 + 4], red[16 + 5]], [77, 84, 255]),
            "{:?}",
            &red[..32]
        );
        assert_eq!(out[15 * 16..].len() % 16, 0);
    }
    #[test]
    fn solid_is_clipped() {
        let mut i = Image::new(5, 4).unwrap();
        i.fill_solid(&Rectangle::new(Point::new(3, -1), Size::new(9, 3)), Rgb565::WHITE)
            .unwrap();
        assert_eq!(i.pixels().iter().filter(|p| **p == 0xFFFF).count(), 4);
        i.fill_solid(&Rectangle::new(Point::new(9, 9), Size::new(9, 3)), Rgb565::WHITE)
            .unwrap();
    }
}
