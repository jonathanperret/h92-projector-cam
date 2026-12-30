//! The flash chip (`camera/flash.md`), from which the camera starts. **Apps only read it.**
//!
//! With the feature `flash-write` a program can change a part that it names first:
//!
//! ```ignore
//! let mut writer = h.flash.writer(0x7F_C000..0x7F_D000)?;      // whole sectors; outside, everything is refused
//! writer.erase(0x7F_C000)?;                                    // one sector of 4 KiB
//! writer.program(0x7F_C010, b"any length, any place")?;        // where it is blank
//! writer.replace(0x7F_C010, b"over something else")?;          // erases by itself if it must
//! ```
//!
//! What comes back as `Ok` was read back and compared.
use gpcv2247f::spifc::Spifc;
#[cfg(feature = "flash-write")]
pub use gpcv2247f::spifc::{Error, Writer, PAGE, SECTOR};
use gpcv2247f::{peripherals, TimedOut};

/// 8 MiB
pub const SIZE: usize = 0x80_0000;
/// What [`Flash::id`] gives on this camera
pub const ID: [u8; 3] = [0x85, 0x60, 0x17];

pub struct Flash(Spifc);

impl Flash {
    pub(crate) fn new(token: peripherals::Spifc) -> Flash {
        Flash(Spifc::new(token))
    }
    /// Everything in the flash, as memory: a slice of [`SIZE`] bytes. The stock firmware's image is at `0x200`.
    pub fn contents(&self) -> &[u8] {
        // SAFETY: the size of the board's chip; a `Writer` borrows the flash for itself alone
        unsafe { self.0.window(SIZE) }
    }
    /// Maker, kind and size: [`ID`].
    pub fn id(&mut self) -> Result<[u8; 3], TimedOut> {
        self.0.id()
    }
    /// 16 bytes that no other camera has.
    pub fn unique_number(&mut self) -> Result<[u8; 16], TimedOut> {
        self.0.unique_number()
    }
    /// Allows changes to this range of the flash, whole sectors of 4 KiB, and to nothing else. Refused on another chip than
    /// the camera's. **What is erased here may be what the camera starts from.**
    #[cfg(feature = "flash-write")]
    pub fn writer(&mut self, range: core::ops::Range<usize>) -> Result<Writer<'_>, Error> {
        self.0.writer(range, ID, SIZE)
    }
}
