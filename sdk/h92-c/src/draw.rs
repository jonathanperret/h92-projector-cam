//! The screen. Everything is clipped to it.
use crate::board::camera;
use core::ffi::{c_char, c_int};
use core::ops::Range;
use h92::embedded_graphics::mono_font::ascii::{FONT_10X20, FONT_6X13};
use h92::embedded_graphics::mono_font::MonoTextStyle;
use h92::embedded_graphics::pixelcolor::raw::RawU16;
use h92::embedded_graphics::text::{Baseline, Text};
use h92::prelude::*;
use h92::screen::{Rows, HEIGHT, WIDTH};

/// The part of `len` pixels from `from` that is in 0..max.
fn clip(from: c_int, len: c_int, max: usize) -> Range<usize> {
    let limit = |v: i64| v.clamp(0, max as i64) as usize;
    let start = limit(from.into());
    start..limit(from as i64 + len.max(0) as i64).max(start)
}

#[no_mangle]
pub extern "C" fn h92_frame() -> *mut u16 {
    camera().screen.frame().0.as_mut_ptr()
}
#[no_mangle]
pub extern "C" fn h92_show() -> bool {
    camera().screen.show().is_ok()
}
#[no_mangle]
pub extern "C" fn h92_swap() -> bool {
    camera().screen.swap().is_ok()
}
#[no_mangle]
pub extern "C" fn h92_screen_is_busy() -> bool {
    camera().screen.is_busy()
}
#[no_mangle]
pub extern "C" fn h92_screen_invert(on: bool) {
    camera().screen.invert(on)
}

#[no_mangle]
pub extern "C" fn h92_screen_in_step(on: bool) {
    camera().screen.set_in_step(on)
}
#[no_mangle]
pub unsafe extern "C" fn h92_draw_rows(rows: *const u16) -> bool {
    if rows.is_null() {
        return false;
    }
    if rows.cast::<Rows>().is_aligned() {
        // SAFETY: the caller's whole picture, aligned
        return camera().screen.draw_rows(unsafe { &*rows.cast::<Rows>() }).is_ok();
    }
    // SAFETY: the caller's whole picture
    unsafe { h92_draw(0, 0, WIDTH as c_int, HEIGHT as c_int, rows, WIDTH) };
    true
}

#[no_mangle]
pub unsafe extern "C" fn h92_start_square(rows: *const u16) -> bool {
    // SAFETY: the caller's
    !rows.is_null() && rows.addr().is_multiple_of(64) && unsafe { camera().screen.start_square(rows) }.is_ok()
}
#[no_mangle]
pub extern "C" fn h92_is_drawing() -> bool {
    camera().screen.is_drawing()
}

#[no_mangle]
pub extern "C" fn h92_clear(colour: u16) {
    camera().screen.frame().fill(colour)
}
#[no_mangle]
pub extern "C" fn h92_fill(x: c_int, y: c_int, w: c_int, h: c_int, colour: u16) {
    let (xs, ys) = (clip(x, w, WIDTH), clip(y, h, HEIGHT));
    let mut camera = camera();
    let frame = camera.screen.frame();
    for x in xs {
        frame.0[x * HEIGHT + HEIGHT - ys.end..x * HEIGHT + HEIGHT - ys.start].fill(colour);
    }
}

#[no_mangle]
pub unsafe extern "C" fn h92_text(x: c_int, y: c_int, s: *const c_char, colour: u16, large: bool) {
    let font = if large { &FONT_10X20 } else { &FONT_6X13 };
    let style = MonoTextStyle::new(font, Rgb565::from(RawU16::new(colour)));
    // SAFETY: the caller's text
    let s = unsafe { crate::text(s) };
    // Far outside, the sums inside `Text` could overflow
    let at = Point::new(x.clamp(-0x4000, 0x4000), y.clamp(-0x4000, 0x4000));
    let _ = Text::with_baseline(&s, at, style, Baseline::Top).draw(camera().screen.frame());
}

/// Puts `pixel(place)` on the screen for each pixel of a picture held in rows of `pitch` pixels.
#[inline(always)]
fn put(x: c_int, y: c_int, w: c_int, h: c_int, pitch: usize, pixel: impl Fn(isize) -> u16) {
    // Small blocks keep both sides in the cache
    const BLOCK: usize = 16;
    let (xs, ys) = (clip(x, w, WIDTH), clip(y, h, HEIGHT));
    let mut camera = camera();
    let frame = &mut camera.screen.frame().0;
    let pitch = pitch as isize;
    for x0 in xs.clone().step_by(BLOCK) {
        for y0 in ys.clone().step_by(BLOCK) {
            let rows = y0..(y0 + BLOCK).min(ys.end);
            for column in x0..(x0 + BLOCK).min(xs.end) {
                let up = &mut frame[column * HEIGHT + HEIGHT - rows.end..column * HEIGHT + HEIGHT - rows.start];
                let mut from = (rows.start as isize - y as isize) * pitch + column as isize - x as isize;
                for to in up.iter_mut().rev() {
                    *to = pixel(from);
                    from += pitch;
                }
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn h92_draw(x: c_int, y: c_int, w: c_int, h: c_int, pixels: *const u16, pitch: usize) {
    if !pixels.is_null() {
        // SAFETY: a pixel of the caller's picture
        put(x, y, w, h, pitch, |i| unsafe { *pixels.offset(i) })
    }
}
#[no_mangle]
pub unsafe extern "C" fn h92_draw_indexed(
    x: c_int,
    y: c_int,
    w: c_int,
    h: c_int,
    pixels: *const u8,
    pitch: usize,
    palette: *const u16,
) {
    if !pixels.is_null() && !palette.is_null() {
        // SAFETY: a pixel of the caller's picture, and one of the palette's 256 colours
        put(x, y, w, h, pitch, |i| unsafe {
            *palette.add(*pixels.offset(i) as usize)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::clip;
    #[test]
    fn clipping() {
        assert_eq!(clip(-5, 10, 320), 0..5);
        assert_eq!(clip(315, 10, 320), 315..320);
        assert!(clip(10, -3, 320).is_empty());
        assert!(clip(400, 10, 320).is_empty() && clip(-400, 10, 320).is_empty());
        assert_eq!(clip(i32::MIN, i32::MAX, 320), 0..0);
        assert_eq!(clip(1, i32::MAX, 320), 1..320);
    }
}
