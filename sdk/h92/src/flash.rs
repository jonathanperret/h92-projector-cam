//! The flash chip (`camera/flash.md`), which holds the stock firmware: **reading only**.
use gpcv2247f::spifc::Spifc;
use gpcv2247f::{peripherals, TimedOut};

/// 8 MiB
pub const SIZE: usize = 0x80_0000;

pub struct Flash(Spifc);

impl Flash {
    pub(crate) fn new(token: peripherals::Spifc) -> Flash {
        Flash(Spifc::new(token))
    }
    /// Everything in the flash, as memory: a slice of [`SIZE`] bytes. The stock firmware's image is at `0x200`.
    pub fn contents(&self) -> &'static [u8] {
        // SAFETY: the size of the board's chip, which no app writes
        unsafe { self.0.window(SIZE) }
    }
    /// Maker, kind and size: `0x85 0x60 0x17` on this camera.
    pub fn id(&mut self) -> Result<[u8; 3], TimedOut> {
        self.0.id()
    }
    /// 16 bytes that no other camera has.
    pub fn unique_number(&mut self) -> Result<[u8; 16], TimedOut> {
        self.0.unique_number()
    }
}
