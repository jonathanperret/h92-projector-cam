//! The memory card (`camera/board.md`, Pins; `soc/sd.md`).
use alloc::rc::Rc;
use core::cell::RefCell;
use gpcv2247f::sdc::{Sdc, Wires};
use gpcv2247f::{dma, gpio, peripherals};

pub use gpcv2247f::sdc::{Card as CardInfo, Error as BlockError, BLOCK};

/// The slot, and the card in it.
pub struct Card {
    sdc: Rc<RefCell<Sdc>>,
}

impl Card {
    pub(crate) fn new(token: peripherals::Sdc0, dma: dma::Channel, pins: &peripherals::Pins) -> Card {
        // SAFETY: the board's pins of the card, which nothing else uses
        unsafe {
            pins.peripheral(gpio::number('D', 10), false);
            pins.peripheral(gpio::number('D', 11), true);
            pins.peripheral(gpio::number('D', 13), false);
        }
        Card {
            // One data wire, as the stock firmware: that the board has the others is not known
            sdc: Rc::new(RefCell::new(Sdc::new(token, dma, Wires::One))),
        }
    }
    /// Finds the card and makes it ready for [`Card::read_blocks`]; at once if it is still the one of before.
    pub fn start(&mut self) -> Result<CardInfo, BlockError> {
        let mut sdc = self.sdc.borrow_mut();
        if sdc.present() {
            if let Some(card) = sdc.card() {
                return Ok(card);
            }
        }
        sdc.start()
    }
    /// Reads whole blocks of 512 bytes, without the file system.
    pub fn read_blocks(&mut self, block: u32, to: &mut [u8]) -> Result<(), BlockError> {
        self.sdc.borrow_mut().read(block, to)
    }
    /// Writes whole blocks of 512 bytes, past the file system: **this can destroy what the card holds.**
    pub fn write_blocks(&mut self, block: u32, from: &[u8]) -> Result<(), BlockError> {
        self.sdc.borrow_mut().write(block, from)
    }
}
