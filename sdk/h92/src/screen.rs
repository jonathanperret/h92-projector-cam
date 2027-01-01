//! The screen, 320 x 240 pixels of 16 bits, as a target of `embedded-graphics` (`camera/screen.md`).
//!
//! What is drawn stays in memory until [`Screen::show`] or [`Screen::swap`] sends it.
use crate::panel::Bus;
use alloc::boxed::Box;
use core::convert::Infallible;
use embedded_graphics::pixelcolor::raw::{RawData, RawU16};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use gpcv2247f::display::Display;
use gpcv2247f::gpio::Output;
use gpcv2247f::image_conv::{ImageConverter, Turn};
use gpcv2247f::{peripherals, TimedOut};

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 240;
pub(crate) const PIXELS: usize = WIDTH * HEIGHT;

/// A picture as the panel wants it. The panel is mounted a quarter turn round, so the pixels go **up the columns**:
/// (x, y) is at `x * 240 + 239 - y`. Going along a column is therefore the fast way to draw.
#[repr(C, align(64))]
pub struct Frame(pub [u16; PIXELS]);

impl Frame {
    /// Place of a pixel; `None` outside the picture.
    #[inline(always)]
    pub fn index(x: i32, y: i32) -> Option<usize> {
        ((0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y)).then(|| Self::at(x as usize, y as usize))
    }
    #[inline(always)]
    const fn at(x: usize, y: usize) -> usize {
        x * HEIGHT + HEIGHT - 1 - y
    }
    #[inline(always)]
    pub fn set(&mut self, x: i32, y: i32, colour: u16) {
        if let Some(i) = Self::index(x, y) {
            self.0[i] = colour;
        }
    }
    pub fn get(&self, x: i32, y: i32) -> Option<u16> {
        Self::index(x, y).map(|i| self.0[i])
    }
    pub fn fill(&mut self, colour: u16) {
        self.0.fill(colour)
    }
    /// Takes a whole picture held in rows, 320 pixels each, from the top left corner.
    pub fn copy_rows(&mut self, rows: &[u16]) {
        assert_eq!(rows.len(), PIXELS);
        // Small blocks keep both sides in the cache
        const BLOCK: usize = 16;
        for x0 in (0..WIDTH).step_by(BLOCK) {
            for y0 in (0..HEIGHT).step_by(BLOCK) {
                for x in x0..x0 + BLOCK {
                    for y in y0..y0 + BLOCK {
                        self.0[Self::at(x, y)] = rows[y * WIDTH + x];
                    }
                }
            }
        }
    }
}

/// A picture in rows of 320 pixels, from the top left corner: (x, y) is at `y * 320 + x`. [`Screen::show_rows`] sends it.
#[repr(C, align(64))]
pub struct Rows(pub [u16; PIXELS]);

impl Rows {
    /// A black picture on the heap, made there: it is too large for the stack.
    pub fn new() -> Box<Rows> {
        // SAFETY: all zeros is a valid array of numbers
        unsafe { Box::new_zeroed().assume_init() }
    }
}

impl OriginDimensions for Frame {
    fn size(&self) -> Size {
        Size::new(WIDTH as u32, HEIGHT as u32)
    }
}
impl DrawTarget for Frame {
    type Color = Rgb565;
    type Error = Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb565>>>(&mut self, pixels: I) -> Result<(), Infallible> {
        for Pixel(p, c) in pixels {
            self.set(p.x, p.y, raw(c));
        }
        Ok(())
    }
    fn fill_solid(&mut self, area: &Rectangle, colour: Rgb565) -> Result<(), Infallible> {
        let area = area.intersection(&self.bounding_box());
        if let Some(end) = area.bottom_right() {
            let (top, bottom) = (area.top_left.y as usize, end.y as usize);
            for x in area.top_left.x as usize..=end.x as usize {
                self.0[Self::at(x, bottom)..=Self::at(x, top)].fill(raw(colour));
            }
        }
        Ok(())
    }
    fn clear(&mut self, colour: Rgb565) -> Result<(), Infallible> {
        self.fill(raw(colour));
        Ok(())
    }
}
pub(crate) fn raw(c: Rgb565) -> u16 {
    RawU16::from(c).into_inner()
}

static mut FRAMES: [Frame; 2] = [const { Frame([0; PIXELS]) }; 2];

pub struct Screen {
    display: Display,
    bus: Bus,
    light: Output,
    converter: ImageConverter,
    /// Where the app draws
    back: &'static mut Frame,
    /// What the display controller sends
    front: &'static mut Frame,
}

impl Screen {
    /// `set_up`: the panel is as this function leaves it, from the program before. Its set-up takes 0.2 s in the dark, and
    /// is left out then: the old picture gives way to a black one, with the light on.
    pub(crate) fn new(
        token: peripherals::Display,
        converter: peripherals::ImageConv,
        pins: &peripherals::Pins,
        light: Output,
        set_up: bool,
    ) -> Screen {
        let mut display = Display::new(token);
        let mut bus = Bus::new(pins);
        if set_up {
            bus.invert(false);
        } else {
            bus.set_up();
        }
        display.start(HEIGHT as u32, WIDTH as u32);
        // SAFETY: there is one token, so this runs once
        let [back, front] = unsafe { &mut *core::ptr::addr_of_mut!(FRAMES) };
        let mut screen = Screen {
            display,
            bus,
            light,
            converter: ImageConverter::new(converter),
            back,
            front,
        };
        // Black before the light goes on, not what the panel's memory held
        let _ = screen.swap();
        let _ = screen.display.wait();
        screen.light.set(true);
        screen
    }
    /// Sends the picture, and keeps it to go on drawing on it. Waits for the end of the one before: with
    /// the panel's refresh, 49.76 pictures a second at most.
    pub fn show(&mut self) -> Result<(), TimedOut> {
        self.swap()?;
        self.back.0.copy_from_slice(&self.front.0);
        Ok(())
    }
    /// Sends the picture, and goes on with an older one: for apps that draw each picture whole. Faster than
    /// [`Screen::show`].
    pub fn swap(&mut self) -> Result<(), TimedOut> {
        // The buffer that becomes free must have been sent
        self.display.wait()?;
        // It may have been written past the cache
        gpcv2247f::cache::invalidate(self.back.0.as_ptr(), 2 * PIXELS);
        core::mem::swap(&mut self.back, &mut self.front);
        crate::remote::about_to_change(self.front, self.back);
        // SAFETY: a static picture, whole, not written until the next `wait` has returned
        unsafe { self.display.send(self.front.0.as_ptr()) }
    }
    /// Whether the last picture is still to be sent, or on its way: [`Screen::show`] and [`Screen::swap`] would wait.
    pub fn is_busy(&self) -> bool {
        self.display.busy()
    }
    /// Waits until the last picture has been sent.
    pub(crate) fn wait(&mut self) -> Result<(), TimedOut> {
        self.display.wait()
    }
    /// Puts a whole picture held in rows in place of the one in memory, without sending it: draw over it, then
    /// [`Screen::swap`]. The chip's image converter does it, in 2.7 ms.
    pub fn draw_rows(&mut self, rows: &Rows) -> Result<(), TimedOut> {
        self.converter
            .turn(&rows.0, WIDTH, HEIGHT, &mut self.back.0, Turn::Right)
    }
    /// Sends a picture held in rows. What is drawn next goes on an older picture, as after [`Screen::swap`].
    pub fn show_rows(&mut self, rows: &Rows) -> Result<(), TimedOut> {
        self.draw_rows(rows)?;
        self.swap()
    }
    /// Starts to turn a square of 240 x 240 pixels in rows into the middle of the picture in memory, and returns at once.
    /// The columns beside it stay. [`Screen::is_drawing`] tells the end, after 1.9 ms.
    ///
    /// # Safety
    /// `rows` has all its pixels, starts at a multiple of 64 bytes and does not change until the end. Until then the picture
    /// in memory is not touched, nor sent.
    pub unsafe fn start_square(&mut self, rows: *const u16) -> Result<(), TimedOut> {
        const LEFT: usize = (WIDTH - HEIGHT) / 2;
        let to = self.back.0[LEFT * HEIGHT..][..HEIGHT * HEIGHT].as_mut_ptr();
        // SAFETY: the caller's, and a part of the frame
        unsafe { self.converter.start(rows, HEIGHT, HEIGHT, to, Turn::Right) }
    }
    pub fn is_drawing(&self) -> bool {
        self.converter.is_busy()
    }
    /// Whether pictures wait for the panel's refresh, so that none is shown half old, half new; they do at first.
    pub fn set_in_step(&mut self, on: bool) {
        self.display.set_in_step(on)
    }
    /// Pictures start with the projector's refresh, and not with the screen's: then they are whole in the projection, and
    /// torn on the screen. The two are never in step.
    pub fn follow_projector(&mut self, on: bool) {
        self.display.follow_second(on)
    }
    /// The memory of the picture itself, to put another in its place.
    pub(crate) fn place(&mut self) -> &mut &'static mut Frame {
        &mut self.back
    }
    /// The picture in memory, for direct access to its pixels.
    pub fn frame(&mut self) -> &mut Frame {
        self.back
    }
    /// The screen's light. Without it the projector still shows the picture.
    pub fn set_light(&mut self, on: bool) {
        self.light.set(on)
    }
    /// Shows all colours inverted, on the projector too, until switched back.
    pub fn invert(&mut self, on: bool) {
        self.display.stop();
        self.bus.invert(on);
        self.display.start(HEIGHT as u32, WIDTH as u32);
    }
}

impl OriginDimensions for Screen {
    fn size(&self) -> Size {
        self.back.size()
    }
}
impl DrawTarget for Screen {
    type Color = Rgb565;
    type Error = Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb565>>>(&mut self, pixels: I) -> Result<(), Infallible> {
        self.back.draw_iter(pixels)
    }
    fn fill_solid(&mut self, area: &Rectangle, colour: Rgb565) -> Result<(), Infallible> {
        self.back.fill_solid(area, colour)
    }
    fn clear(&mut self, colour: Rgb565) -> Result<(), Infallible> {
        self.back.clear(colour)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame() -> alloc::boxed::Box<Frame> {
        alloc::boxed::Box::new(Frame([0; PIXELS]))
    }
    #[test]
    fn corners() {
        assert_eq!(Frame::index(0, 0), Some(239));
        assert_eq!(Frame::index(0, 239), Some(0));
        assert_eq!(Frame::index(319, 0), Some(PIXELS - 1));
        assert_eq!((Frame::index(320, 0), Frame::index(0, -1)), (None, None));
    }
    #[test]
    fn solid_is_clipped_and_equals_pixel_by_pixel() {
        let area = Rectangle::new(Point::new(-5, 200), Size::new(20, 100));
        let (mut a, mut b) = (frame(), frame());
        a.fill_solid(&area, Rgb565::RED).unwrap();
        b.draw_iter(area.points().map(|p| Pixel(p, Rgb565::RED))).unwrap();
        assert!(a.0 == b.0);
        assert_eq!(a.0.iter().filter(|p| **p != 0).count(), 15 * 40);
    }
    #[test]
    fn rows() {
        let rows: alloc::vec::Vec<u16> = (0..PIXELS).map(|i| i as u16).collect();
        let mut f = frame();
        f.copy_rows(&rows);
        assert_eq!(f.get(7, 3), Some((3 * WIDTH + 7) as u16));
    }
}
