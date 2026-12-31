//! The two scalers: a picture in memory to another size and format (`soc/scaler.md`). `SCALER1` also takes the camera's
//! pictures: [`Live`].
use crate::reg::Reg;
use crate::regs::scaler::*;
use crate::time::Micros;
use crate::{cache, mem, peripherals, TimedOut};

/// How the pixels lie in memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// 16 bits a pixel. The scalers write it, and cannot read it
    Rgb565,
    /// Bytes Cr, Y0, Cb, Y1 for two pixels
    Vyuy,
    /// Three lines of bytes for two of pixels: the luminance of the first, the chrominance of both, the luminance of the
    /// second. Width and height are even
    Gp420,
}

impl Format {
    /// Size of a picture, in units of 16 bits.
    pub const fn len(self, width: usize, height: usize) -> usize {
        match self {
            Format::Gp420 => width * height / 4 * 3,
            _ => width * height,
        }
    }
    /// Bits of `R_SCALER_CTRL`.
    const fn input(self) -> u32 {
        match self {
            Format::Rgb565 => panic!("the scalers read no RGB565"),
            Format::Vyuy => 4 << 4,
            Format::Gp420 => 6 << 16 | 4 << 4,
        }
    }
    /// The same; the stock firmware uses `Rgb565` and `Gp420`, and `Vyuy` is inferred.
    const fn output(self) -> u32 {
        match self {
            Format::Rgb565 => 4 << 8,
            Format::Vyuy => 0,
            Format::Gp420 => 6 << 8,
        }
    }
}

const START: u32 = 1;
const NEXT_PART: u32 = 1 << 1;
const RESET: u32 = 1 << 2;
const SECOND_ON: u32 = 1 << 12;
/// Colour outside the picture: black
const OUTSIDE: u32 = 0x8000_8080;
/// The stock firmware always writes it to `SCALER_38`
const VALUE_38: u32 = 0x8020;
const FLAGS_CLEAR: u32 = 0xFFFE_FFFF;
/// All but the end of a buffer of the second output, as the stock firmware does
const INTERRUPTS: u32 = 0xFFFF_BFFF;
const FROM_MEMORY: u32 = 1 << 16;
const FROM_CAMERA: u32 = 0x2181;

const DONE: u32 = 1 << 1;
const PART_USED: u32 = 1 << 8;
const END_OF_PICTURE: u32 = 1 << 17;

/// Width and height have 13 bits
pub const MAX: usize = 0x1FFF;
/// What pictures start at a multiple of, in bytes
pub const ALIGN: usize = 16;

/// A token of [`crate::Peripherals`] for a scaler.
pub trait Token {
    const NUMBER: usize;
}
impl Token for peripherals::Scaler0 {
    const NUMBER: usize = 0;
}
impl Token for peripherals::Scaler1 {
    const NUMBER: usize = 1;
}

/// One scaling, for the parts that the drivers of this crate give one after the other.
pub(crate) struct Job {
    pub from: Format,
    /// Pixels from one input line to the next, and those used of them
    pub stride: usize,
    pub width: usize,
    pub height: usize,
    /// The input comes in parts of 32 lines
    pub in_parts: bool,
    pub to: Format,
    pub to_width: usize,
    pub to_height: usize,
}

pub struct Scaler {
    number: usize,
}

impl Scaler {
    pub fn new<T: Token>(_token: T) -> Scaler {
        let s = Scaler { number: T::NUMBER };
        s.stop();
        s
    }
    fn reg(&self, r: Reg) -> Reg {
        r.step(self.number, STRIDE)
    }
    pub(crate) fn stop(&self) {
        self.reg(R_SCALER_CTRL).write(0);
        self.reg(INT_CTRL).write(0);
        self.reg(INT_FLAG).write(FLAGS_CLEAR);
    }
    /// As the stock firmware does before each use, in its order.
    fn reset(&self, source: u32) {
        self.reg(R_SCALER_CTRL).write(RESET);
        self.reg(INT_CTRL).write(0);
        self.reg(INT_FLAG).write(FLAGS_CLEAR);
        self.reg(R_SCALER_CTRL).write(0);
        for r in [
            R_SCALER_X_START,
            R_SCALER_Y_START,
            OUT_LINES,
            R_SCALER_OUT_BOND_COLOR,
            SCALER_50,
            SCALER_60,
            SCALER_34,
            FACTOR_CTRL,
            SCALER_C0,
            SCALER_C4,
            R_SCALER_OUT_WIDTH,
            R_SCALER_OUT_HEIGHT,
            SCALER_D0,
            SCALER_D4,
            SCALER_B0,
            SCALER_B4,
        ] {
            self.reg(r).write(0);
        }
        self.reg(SOURCE).write(FROM_MEMORY);
        if source != FROM_MEMORY {
            self.reg(SOURCE).write(source);
        }
    }

    /// Makes `to` from `from`, each with its format, width and height, and waits for the end. The proportions need not
    /// be the same.
    ///
    /// # Panics
    /// If `from` is RGB565, a slice is not [`Format::len`] long, does not start at a multiple of [`ALIGN`] bytes, or a side is more than
    /// [`MAX`].
    pub fn scale(
        &mut self,
        from: (&[u16], Format, usize, usize),
        to: (&mut [u16], Format, usize, usize),
    ) -> Result<(), TimedOut> {
        let (input, input_format, width, height) = from;
        let (output, output_format, to_width, to_height) = to;
        assert!(input.len() == input_format.len(width, height));
        assert!((input.as_ptr() as usize).is_multiple_of(ALIGN));
        let job = Job {
            from: input_format,
            stride: width,
            width,
            height,
            in_parts: false,
            to: output_format,
            to_width,
            to_height,
        };
        cache::drain();
        self.start(&job, input.as_ptr(), output);
        let end = self.wait_part(limit(width * height + to_width * to_height));
        self.stop();
        cache::invalidate(output.as_ptr(), 2 * output.len());
        end.map(|_| ())
    }

    /// Starts on the first part, at `input`.
    pub(crate) fn start(&self, job: &Job, input: *const u16, output: &mut [u16]) {
        for side in [job.stride, job.height, job.to_width, job.to_height] {
            assert!((1..=MAX).contains(&side));
        }
        assert!(output.len() == job.to.len(job.to_width, job.to_height));
        assert!((output.as_ptr() as usize).is_multiple_of(ALIGN));
        self.reset(FROM_MEMORY);
        self.reg(R_SCALER_IN_WIDTH).write(job.stride as u32 - 1);
        self.reg(R_SCALER_IN_HEIGHT).write(job.height as u32 - 1);
        self.reg(R_SCALER_OUT_WIDTH).write(job.to_width as u32 - 1);
        self.reg(R_SCALER_OUT_HEIGHT).write(job.to_height as u32 - 1);
        let (x, x_reduces) = factor(job.width, job.to_width);
        let (y, y_reduces) = factor(job.height, job.to_height);
        self.reg(R_SCALER_X_FACTOR).write(x);
        self.reg(R_SCALER_Y_FACTOR).write(y);
        self.reg(FACTOR_CTRL)
            .write((x_reduces as u32) << 16 | (y_reduces as u32) << 17);
        self.reg(IN_ADDR).write(mem::low_address(input));
        self.reg(R_SCALER_CTRL).write(job.from.input());
        let to = mem::low_address(output.as_ptr());
        self.reg(OUT_ADDR_A).write(to);
        self.reg(OUT_ADDR_B).write(to);
        const PARTS_OF_32: u32 = 3 << 16;
        let parts = if job.in_parts { PARTS_OF_32 } else { 0 };
        self.reg(OUT_LINES).write(parts | job.to_height as u32);
        self.reg(R_SCALER_CTRL).write(job.from.input() | job.to.output());
        self.reg(R_SCALER_OUT_BOND_COLOR).write(OUTSIDE);
        self.reg(SCALER_38).write(VALUE_38);
        self.reg(INT_CTRL).write(INTERRUPTS);
        self.reg(R_SCALER_CTRL).set(START);
    }
    /// Goes on with the next part, at `input`.
    pub(crate) fn next(&self, input: *const u16) {
        self.reg(IN_ADDR).write(mem::low_address(input));
        self.reg(R_SCALER_CTRL).set(NEXT_PART);
    }
    /// Waits until the part has been used. True when the picture is done.
    pub(crate) fn wait_part(&self, limit: Micros) -> Result<bool, TimedOut> {
        self.reg(INT_FLAG).wait_set(DONE | PART_USED, limit)?;
        let flags = self.reg(INT_FLAG).read();
        self.reg(INT_FLAG).write(flags);
        Ok(flags & DONE != 0)
    }
}

/// A factor for the scaler, and whether it is one that makes the picture smaller: output pixels for each input pixel then,
/// else the inverse.
fn factor(from: usize, to: usize) -> (u32, bool) {
    if to < from {
        (((to as u32) << 16).div_ceil(from as u32), true)
    } else {
        (((from as u32) << 16) / to as u32, false)
    }
}

/// Far more than the block needs, if it takes about a clock cycle for a pixel.
fn limit(pixels: usize) -> Micros {
    Micros(100_000 + pixels as u64 / 8)
}

/// `SCALER1` with the pictures of the image processor, one after the other without end: each made smaller, as RGB565,
/// and if asked for whole, as [`Format::Gp420`].
pub struct Live {
    scaler: Scaler,
}

/// What the scaler is given while no memory waits for a picture.
pub const NOWHERE: u32 = 0xF850_0000;

/// Flags of [`Live::flags`].
#[derive(Clone, Copy, Debug)]
pub struct LiveFlags(u32);
impl LiveFlags {
    /// A picture is complete. The scaler has taken the address for the next one: those set now are for the one after it
    pub fn end_of_picture(self) -> bool {
        self.0 & END_OF_PICTURE != 0
    }
}

impl Live {
    pub fn new(token: peripherals::Scaler1) -> Live {
        Live {
            scaler: Scaler::new(token),
        }
    }
    /// Starts with pictures of `width` x `height`, made `to_width` x `to_height`. They go nowhere until
    /// [`Live::set_target`]. The line of the scaler, [`crate::interrupt::Irq::Scaler1`], then has an interrupt for each.
    pub fn start(&mut self, width: usize, height: usize, to_width: usize, to_height: usize) {
        for side in [width, height, to_width, to_height] {
            assert!((1..=MAX).contains(&side));
        }
        assert!(to_width <= width && to_height <= height);
        let s = &self.scaler;
        // As the stock firmware does in Video, in its order
        s.reset(FROM_CAMERA);
        for v in [0, 0, Format::Rgb565.output()] {
            s.reg(R_SCALER_CTRL).write(v);
        }
        for r in [OUT_ADDR_A, OUT_ADDR_B, OUT2_ADDR_A, OUT2_ADDR_B] {
            s.reg(r).write(NOWHERE);
        }
        s.reg(OUT2_LINES).write(height as u32);
        s.reg(R_SCALER_IN_WIDTH).write(width as u32 - 1);
        s.reg(R_SCALER_IN_HEIGHT).write(height as u32 - 1);
        s.reg(R_SCALER_OUT_WIDTH).write(to_width as u32 - 1);
        s.reg(R_SCALER_OUT_HEIGHT).write(to_height as u32 - 1);
        s.reg(R_SCALER_X_FACTOR)
            .write(((to_width as u32) << 16).div_ceil(width as u32));
        s.reg(R_SCALER_Y_FACTOR)
            .write(((to_height as u32) << 16).div_ceil(height as u32));
        s.reg(R_SCALER_X_START).write(0);
        s.reg(R_SCALER_Y_START).write(0);
        s.reg(OUT_LINES).write(to_height as u32);
        s.reg(SCALER_C0).write(0);
        s.reg(SCALER_C4).write(0);
        s.reg(FACTOR_CTRL).write(3 << 16);
        s.reg(SCALER_38).write(VALUE_38);
        // The stock firmware has bit 27 on from here, and bit 12 for the second output
        const BIT_27: u32 = 1 << 27;
        let ctrl = BIT_27 | Format::Rgb565.output();
        s.reg(R_SCALER_CTRL).write(ctrl);
        s.reg(OUT_LINES).write(to_height as u32);
        s.reg(R_SCALER_CTRL).write(ctrl | SECOND_ON);
        const TAKE_TURNS: u32 = 1 << 14;
        s.reg(OUT2_LINES).write(TAKE_TURNS | height as u32);
        s.reg(INT_CTRL).write(INTERRUPTS);
        s.reg(R_SCALER_CTRL).write(ctrl | SECOND_ON | START);
    }
    /// Where the pictures go, `to_width * to_height` pixels each, from the one on that starts after the next
    /// [`LiveFlags::end_of_picture`]; `None`: nowhere.
    ///
    /// # Safety
    /// The memory is written until another target has been set and two pictures have ended, or until [`Live::stop`].
    pub unsafe fn set_target(&self, to: Option<*mut u16>) {
        // The two are used in turn, always
        self.scaler.reg(OUT_ADDR_A).write(address(to));
        self.scaler.reg(OUT_ADDR_B).write(address(to));
    }
    /// The same for the whole pictures, in [`Format::Gp420`].
    ///
    /// # Safety
    /// As for [`Live::set_target`].
    pub unsafe fn set_whole_target(&self, to: Option<*mut u16>) {
        self.scaler.reg(OUT2_ADDR_A).write(address(to));
        self.scaler.reg(OUT2_ADDR_B).write(address(to));
    }
    /// What has happened since the last call. For the interrupt handler: it clears the interrupt.
    pub fn flags(&self) -> LiveFlags {
        let flags = self.scaler.reg(INT_FLAG).read();
        self.scaler.reg(INT_FLAG).write(flags);
        LiveFlags(flags)
    }
    pub fn stop(&mut self) {
        self.scaler.stop();
    }
}

fn address(to: Option<*mut u16>) -> u32 {
    to.map_or(NOWHERE, |p| mem::low_address(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The stock firmware's own values.
    #[test]
    fn factors() {
        assert_eq!(factor(960, 320), (0x5556, true));
        assert_eq!(factor(320, 320), (0x1_0000, false));
        assert_eq!(factor(640, 1280), (0x8000, false));
    }
    #[test]
    fn lengths() {
        assert_eq!(Format::Gp420.len(320, 240) * 2, 115_200);
        assert_eq!(Format::Vyuy.len(320, 240) * 2, 153_600);
    }
}
