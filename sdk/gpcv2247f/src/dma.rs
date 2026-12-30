//! DMA, four channels (`soc/dma.md`).
use crate::reg::Reg;
use crate::regs::dma::*;
use crate::time::{wait_until, Micros};
use crate::{cache, mem, peripherals, TimedOut};

const START: u32 = 1;
const RESET: u32 = 1 << 9;
// Bits 8, 7, 6, 3 and 2 as in what the BootROM and the stock firmware write
/// With the peripheral's address held, bits 6 and 7
const TO_PERIPHERAL: u32 = 1 << 10 | 1 << 6;
const FROM_PERIPHERAL: u32 = 1 << 11 | 1 << 7;
const PACED: u32 = 1 << 14 | 1 << 2;
const INTERRUPT: u32 = 1 << 8 | 1 << 3;
/// The longest time allowed, in `R_DMA0_MISC`; the BootROM's
const PATIENCE: u32 = 0xFF << 4;
const BURST_8: u32 = 2 << 16;
const WORDS: u32 = (Unit::Word as u32) << 12;

/// Who gives the pace, and the address of its data register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub number: u8,
    pub register: u32,
}
impl Request {
    pub const DAC: Request = Request {
        number: 0x0A,
        register: 0xC00E_0004,
    };
    pub const MIC: Request = Request {
        number: 0x0F,
        register: 0xC020_0014,
    };
    pub const CARD_WRITE: Request = Request {
        number: 0x18,
        register: 0xC026_0000,
    };
    pub const CARD_READ: Request = Request {
        number: 0x18,
        register: 0xC026_0004,
    };
}

/// Size of one transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Unit {
    Byte = 0,
    Halfword = 1,
    Word = 2,
}

/// A token of [`crate::Peripherals`] for a channel.
pub trait Token {
    const NUMBER: u8;
}
macro_rules! token {
    ($($name:ident = $n:expr),*) => { $(impl Token for peripherals::$name { const NUMBER: u8 = $n; })* };
}
token!(Dma0 = 0, Dma1 = 1, Dma2 = 2, Dma3 = 3);

/// One channel. All channels share the interrupt line [`crate::interrupt::Irq::Dma`].
pub struct Channel {
    n: u8,
}

impl Channel {
    pub fn new<T: Token>(_: T) -> Channel {
        let c = Channel { n: T::NUMBER };
        c.reset();
        c
    }
    pub fn number(&self) -> u8 {
        self.n
    }
    fn reg(&self, first: Reg) -> Reg {
        first.step(self.n as usize, STRIDE)
    }
    /// Stops what the channel does.
    pub fn reset(&self) {
        self.reg(R_DMA0_CTRL).write(RESET);
        self.reg(R_DMA0_CTRL).write(0);
        self.clear();
    }
    /// Whether the transfer is over. Stays so until [`Channel::clear`] or the next start.
    pub fn done(&self) -> bool {
        R_DMA_INT.any(1 << self.n)
    }
    /// Whether the transfer that is over ran out of time.
    pub fn failed(&self) -> bool {
        R_DMA_INT.any(0x10 << self.n)
    }
    pub fn clear(&self) {
        R_DMA_INT.write(0x11 << self.n);
    }
    pub fn wait(&self, limit: Micros) -> Result<(), TimedOut> {
        let r = wait_until(limit, || self.done());
        if r.is_err() {
            self.reset();
        }
        r
    }
    fn select(&self, request: u8) {
        let (low, high) = (self.n as u32 * 4, self.n as u32 + 8);
        critical_section::with(|_| {
            R_DMA_DEVICE.modify(|v| v & !(0xF << low) | (request as u32 & 0xF) << low);
            R_DMA_CEMODE.modify(|v| v & !(1 << high) | (request as u32 >> 4 & 1) << high);
        })
    }
    fn go(&self, from: u32, to: u32, count: usize, ctrl: u32) {
        cache::drain();
        self.clear();
        self.reg(R_DMA0_SRC_ADDR).write(from);
        self.reg(R_DMA0_TAR_ADDR).write(to);
        self.reg(R_DMA0_TX_COUNT).write(count as u32);
        self.reg(R_DMA0_MISC).modify(|v| v & !0xFF0 | PATIENCE);
        // Bursts for whole ones only, as the stock firmware does for the card
        let burst = if count % 8 == 0 && ctrl & WORDS != 0 {
            BURST_8
        } else {
            0
        };
        self.reg(R_DMA0_CTRL).write(ctrl | burst | INTERRUPT | START);
    }

    /// Starts `count` units from memory to a peripheral.
    ///
    /// # Safety
    /// The memory at `from` must stay as it is until the transfer is over.
    pub unsafe fn send(&mut self, from: *const u8, count: usize, unit: Unit, to: Request) {
        self.select(to.number);
        let ctrl = PACED | TO_PERIPHERAL | (unit as u32) << 12;
        self.go(mem::bus_address(from), to.register, count, ctrl);
    }
    /// Starts `count` units from a peripheral to memory. When it is over, [`cache::invalidate`] the memory before
    /// reading it, or read it through [`mem::uncached`].
    ///
    /// # Safety
    /// Nothing else may use the memory at `to` until the transfer is over.
    pub unsafe fn receive(&mut self, to: *mut u8, count: usize, unit: Unit, from: Request) {
        self.select(from.number);
        let ctrl = PACED | FROM_PERIPHERAL | (unit as u32) << 12;
        self.go(from.register, mem::bus_address(to), count, ctrl);
    }
    /// Copies words within the memory, and waits for the end.
    pub fn copy(&mut self, from: &[u32], to: &mut [u32]) -> Result<(), TimedOut> {
        assert_eq!(from.len(), to.len());
        if from.is_empty() {
            return Ok(());
        }
        let ctrl = WORDS;
        self.go(
            mem::bus_address(from.as_ptr()),
            mem::bus_address(to.as_ptr()),
            from.len(),
            ctrl,
        );
        self.wait(Micros(1000 + from.len() as u64))?;
        cache::invalidate(to.as_ptr(), 4 * to.len());
        Ok(())
    }
}

/// Stops all channels, whoever started them.
pub fn reset_all() {
    for n in 0..4 {
        R_DMA0_CTRL.step(n, STRIDE).write(RESET);
        R_DMA0_CTRL.step(n, STRIDE).write(0);
    }
    R_DMA_INT.write(0xFF);
}
