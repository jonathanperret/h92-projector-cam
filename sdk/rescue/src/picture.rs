//! What the screen says, once.
use core::convert::Infallible;
use core::ptr::addr_of_mut;
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::pixelcolor::raw::{RawData, RawU16};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::text::Text;
use gpcv2247f::display::Display;
use gpcv2247f::gpio::number;
use gpcv2247f::peripherals;

#[path = "../../h92/src/panel.rs"]
#[allow(dead_code)] // one of its commands is for apps
mod panel;

const TEXT: &str = "Rescue\n\nOn the computer:\ntools/rescue.py\n\nPower button: leave\nHeld for 3 s: BootROM";
const WIDTH: usize = 320;
const HEIGHT: usize = 240;

/// (x, y) is at `x * 240 + 239 - y` (`camera/screen.md`).
#[repr(C, align(64))]
struct Frame([u16; WIDTH * HEIGHT]);
static mut FRAME: Frame = Frame([0; WIDTH * HEIGHT]);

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
            if self.bounding_box().contains(p) {
                self.0[p.x as usize * HEIGHT + HEIGHT - 1 - p.y as usize] = RawU16::from(c).into_inner();
            }
        }
        Ok(())
    }
}

/// Takes a quarter of a second. Every wait in it ends, whatever the hardware does.
pub fn show(token: peripherals::Display, pins: &peripherals::Pins) {
    // SAFETY: the tokens are there once, so this runs once
    let frame = unsafe { &mut *addr_of_mut!(FRAME) };
    // SAFETY: the light of the screen, taken here only
    let mut light = unsafe { pins.output(number('C', 5), false) };
    let _ = Text::new(TEXT, Point::new(30, 60), MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE)).draw(frame);
    let mut display = Display::new(token);
    let mut bus = panel::Bus::new(pins);
    bus.set_up();
    display.start(HEIGHT as u32, WIDTH as u32);
    // The panel's refresh comes as an interrupt, and those are off
    display.set_in_step(false);
    // SAFETY: a whole picture, which stays
    let _ = unsafe { display.send(frame.0.as_ptr()) };
    let _ = display.wait();
    light.set(true);
}
