//! The image converter: turns or mirrors a picture from one place in the memory to another (`soc/display.md`, Image
//! converter).
use crate::regs::image_conv::*;
use crate::time::Micros;
use crate::{cache, mem, peripherals, TimedOut};

/// What to do with the picture. There is no plain copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Turn {
    /// A quarter turn to the right
    Right = 0,
    Half = 1,
    /// A quarter turn to the left
    Left = 2,
    /// Left and right exchanged
    Mirror = 3,
    /// Top and bottom exchanged
    Flip = 4,
    /// Lines and columns exchanged
    Transpose = 5,
    /// The same, then half a turn
    TransposeHalf = 6,
}

/// RGB565 to RGB565. Without bit 11 the end never comes.
const RGB565: u32 = 0x1_2800;
const START_OR_BUSY: u32 = 1;
const FINISHED: u32 = 1;
/// What pictures start at a multiple of, in bytes: smaller ones have not been tried.
pub const ALIGN: usize = 64;
/// Width and height have 12 bits
const MAX: usize = 0xFFF;

pub struct ImageConverter {
    _token: peripherals::ImageConv,
}

impl ImageConverter {
    pub fn new(token: peripherals::ImageConv) -> ImageConverter {
        // The stock firmware may have started a picture
        let _ = START.wait_clear(START_OR_BUSY, limit(0));
        MODE.write(0);
        DONE.write(FINISHED);
        ImageConverter { _token: token }
    }
    /// Turns the picture `from`, `width` by `height` pixels in rows, RGB565, into `to`, and waits for the end: 2.7 ms for
    /// 320 x 240. Both must start at a multiple of [`ALIGN`].
    pub fn turn(
        &mut self,
        from: &[u16],
        width: usize,
        height: usize,
        to: &mut [u16],
        turn: Turn,
    ) -> Result<(), TimedOut> {
        assert!((1..=MAX).contains(&width) && (1..=MAX).contains(&height));
        assert!(from.len() == width * height && to.len() == from.len());
        assert!((from.as_ptr() as usize).is_multiple_of(ALIGN) && (to.as_ptr() as usize).is_multiple_of(ALIGN));
        // SAFETY: checked above, and the end is waited for
        unsafe { self.start(from.as_ptr(), width, height, to.as_mut_ptr(), turn)? };
        let end = DONE.wait_set(FINISHED, limit(from.len()));
        DONE.write(FINISHED);
        cache::invalidate(to.as_ptr(), 2 * to.len());
        end
    }
    /// Starts it, and returns at once: [`ImageConverter::is_busy`] tells the end. What the cache holds of `to` is old then:
    /// [`cache::invalidate`]. Waits for one that is still under way.
    ///
    /// # Safety
    /// Until the end, `width * height` pixels at `from` are read, and as many written at `to`. Both start at a multiple of
    /// [`ALIGN`].
    pub unsafe fn start(
        &mut self,
        from: *const u16,
        width: usize,
        height: usize,
        to: *mut u16,
        turn: Turn,
    ) -> Result<(), TimedOut> {
        // One that did not end in time still writes to its own target
        START.wait_clear(START_OR_BUSY, limit(0))?;
        cache::drain();
        let source = mem::bus_address(from);
        SOURCE.write(source);
        SOURCE2.write(source);
        TARGET.write(mem::bus_address(to));
        WIDTH.write(width as u32);
        HEIGHT.write(height as u32);
        MODE.write(RGB565 | turn as u32);
        DONE.write(FINISHED);
        START.write(START_OR_BUSY);
        Ok(())
    }
    pub fn is_busy(&self) -> bool {
        START.any(START_OR_BUSY)
    }
}

/// Some ten times what was measured, 35 ns for a pixel.
fn limit(pixels: usize) -> Micros {
    Micros(20_000 + pixels as u64 / 3)
}
