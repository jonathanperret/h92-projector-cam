//! DMA, four channels (`soc/dma.md`).
use crate::interrupt::{self, Irq};
use crate::reg::Reg;
use crate::regs::dma::*;
use crate::time::{wait_until, Micros};
use crate::{cache, mem, peripherals, TimedOut};
use core::cell::Cell;
use critical_section::Mutex;

const START: u32 = 1;
const RESET: u32 = 1 << 9;
/// The peripheral is the destination, whose address stays (6); bit 2 is always set with these
const TO_PERIPHERAL: u32 = 1 << 10 | 1 << 6 | 1 << 2;
/// The peripheral is the source, whose address stays (7)
const FROM_PERIPHERAL: u32 = 1 << 11 | 1 << 7 | 1 << 2;
const PACED: u32 = 1 << 14;
/// Bit 8, interrupt; bit 3 is set with it in every transfer of the stock firmware
const INTERRUPT: u32 = 1 << 8 | 1 << 3;
/// The longest time allowed, in `R_DMA0_MISC`; the BootROM's
const PATIENCE: u32 = 0xFF << 4;
const BURST_4: u32 = 1 << 16;
const BURST_8: u32 = 2 << 16;

/// Bursts as the stock firmware chooses them for a single transfer.
const fn burst(count: usize) -> u32 {
    match count {
        c if c.is_multiple_of(8) => BURST_8,
        c if c.is_multiple_of(4) => BURST_4,
        _ => 0,
    }
}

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

type Handler = Cell<Option<fn()>>;
static HANDLERS: Mutex<[Handler; 4]> = Mutex::new([const { Cell::new(None) }; 4]);
/// Bits of `R_DMA_INT` that the interrupt has seen, for channels without a handler: [`Channel::done`] still tells them.
static SEEN: Mutex<Cell<u8>> = Mutex::new(Cell::new(0));

/// The interrupt of all channels.
fn serve() {
    let status = R_DMA_INT.read();
    for n in (0..4).filter(|n| status & 0x11 << n != 0) {
        R_DMA_INT.write(0x11 << n);
        let handler = critical_section::with(|cs| {
            let handler = HANDLERS.borrow(cs)[n].get();
            if handler.is_none() {
                let seen = SEEN.borrow(cs);
                seen.set(seen.get() | (status & 0x11 << n) as u8);
            }
            handler
        });
        if let Some(handler) = handler {
            handler()
        }
    }
}

/// One channel. All channels share the interrupt line [`crate::interrupt::Irq::Dma`].
pub struct Channel {
    n: u8,
    /// The stream that it is in, and whether that goes to the peripheral
    stream: Cell<Option<(Request, bool)>>,
}

impl Channel {
    pub fn new<T: Token>(_: T) -> Channel {
        let c = Channel {
            n: T::NUMBER,
            stream: Cell::new(None),
        };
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
        self.stream.set(None);
        self.reg(R_DMA0_CTRL).write(RESET);
        self.reg(R_DMA0_CTRL).write(0);
        self.clear();
    }
    /// Whether the transfer is over. Stays so until [`Channel::clear`] or the next start.
    pub fn done(&self) -> bool {
        self.status(0x11)
    }
    /// Whether the transfer that is over ran out of time ([`Channel::allow_longest`]).
    pub fn failed(&self) -> bool {
        self.status(0x10)
    }
    fn status(&self, bit: u8) -> bool {
        let bit = bit << self.n;
        // The register first: the interrupt moves the bits from there to the variable
        R_DMA_INT.any(bit as u32) || critical_section::with(|cs| SEEN.borrow(cs).get() & bit != 0)
    }
    /// Gives each transfer the longest time that the channel can allow.
    pub(crate) fn allow_longest(&self) {
        self.reg(R_DMA0_MISC).modify(|v| v & !0xFF0 | PATIENCE);
    }
    pub fn clear(&self) {
        R_DMA_INT.write(0x11 << self.n);
        critical_section::with(|cs| {
            let seen = SEEN.borrow(cs);
            seen.set(seen.get() & !(0x11 << self.n));
        })
    }
    /// Calls `handler` in the interrupt at the end of each transfer. [`Channel::done`] tells nothing any more then.
    pub fn on_done(&self, handler: fn()) {
        critical_section::with(|cs| HANDLERS.borrow(cs)[self.n as usize].set(Some(handler)));
        interrupt::listen(Irq::Dma, serve);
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
        // A channel stays on after a transfer with the card, and would start at the count, in the direction of before
        self.stream.set(None);
        self.reg(R_DMA0_CTRL).write(RESET);
        self.clear();
        self.reg(R_DMA0_SRC_ADDR).write(from);
        self.reg(R_DMA0_TAR_ADDR).write(to);
        self.reg(R_DMA0_TX_COUNT).write(count as u32);
        self.reg(R_DMA0_CTRL).write(ctrl | INTERRUPT | START);
    }

    /// Starts `count` units from memory to a peripheral.
    ///
    /// # Safety
    /// The memory at `from` must stay as it is until the transfer is over.
    pub unsafe fn send(&mut self, from: *const u8, count: usize, unit: Unit, to: Request) {
        self.select(to.number);
        let ctrl = PACED | TO_PERIPHERAL | burst(count) | (unit as u32) << 12;
        self.go(mem::bus_address(from), to.register, count, ctrl);
    }
    /// As [`Channel::send`], for a stream without gaps: the channel stays on at the end, for
    /// [`Channel::continue_send`]. [`Channel::reset`] ends it.
    ///
    /// # Safety
    /// As for [`Channel::send`].
    pub unsafe fn begin_send(&mut self, from: *const u8, count: usize, unit: Unit, to: Request) {
        self.select(to.number);
        let ctrl = PACED | TO_PERIPHERAL | (unit as u32) << 12;
        self.go(mem::bus_address(from), to.register, count, ctrl);
        self.stream.set(Some((to, true)));
    }
    /// The next buffer of a stream, when the one before is over: the peripheral's own queue bridges the gap.
    ///
    /// # Safety
    /// As for [`Channel::send`].
    pub unsafe fn continue_send(&mut self, from: *const u8, count: usize, to: Request) {
        self.same_stream((to, true));
        self.go_on(mem::bus_address(from), to.register, count);
    }
    /// Starts `count` units from a peripheral to memory. When it is over, [`cache::invalidate`] the memory before
    /// reading it, or read it through [`mem::uncached`].
    ///
    /// # Safety
    /// Nothing else may use the memory at `to` until the transfer is over.
    pub unsafe fn receive(&mut self, to: *mut u8, count: usize, unit: Unit, from: Request) {
        self.select(from.number);
        let ctrl = PACED | FROM_PERIPHERAL | burst(count) | (unit as u32) << 12;
        self.go(from.register, mem::bus_address(to), count, ctrl);
    }
    /// As [`Channel::receive`], for a stream: see [`Channel::begin_send`].
    ///
    /// # Safety
    /// As for [`Channel::receive`].
    pub unsafe fn begin_receive(&mut self, to: *mut u8, count: usize, unit: Unit, from: Request) {
        self.select(from.number);
        let ctrl = PACED | FROM_PERIPHERAL | (unit as u32) << 12;
        self.go(from.register, mem::bus_address(to), count, ctrl);
        self.stream.set(Some((from, false)));
    }
    /// One more buffer for a stream, while the one before is being filled or right after it: the channel goes on to it
    /// by itself.
    ///
    /// # Safety
    /// As for [`Channel::receive`].
    pub unsafe fn continue_receive(&mut self, to: *mut u8, count: usize, from: Request) {
        self.same_stream((from, false));
        self.go_on(from.register, mem::bus_address(to), count);
    }
    /// The count starts a channel with the control that it has, so only a stream may go on.
    fn same_stream(&self, stream: (Request, bool)) {
        debug_assert_eq!(
            self.stream.get(),
            Some(stream),
            "DMA channel {}: no such stream runs",
            self.n
        );
    }
    /// Source, target, count, in this order, with the control word left as it is: as the stock firmware does.
    fn go_on(&self, from: u32, to: u32, count: usize) {
        cache::drain();
        self.reg(R_DMA0_SRC_ADDR).write(from);
        self.reg(R_DMA0_TAR_ADDR).write(to);
        self.reg(R_DMA0_TX_COUNT).write(count as u32);
    }
    /// Copies words within the memory, and waits for the end.
    pub fn copy(&mut self, from: &[u32], to: &mut [u32]) -> Result<(), TimedOut> {
        assert_eq!(from.len(), to.len());
        if from.is_empty() {
            return Ok(());
        }
        let ctrl = BURST_8 | (Unit::Word as u32) << 12;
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
    // As the stock firmware's start: no line length; bit 0 of the mode set, its role unknown
    R_DMA_LINE_LEN.write(0);
    R_DMA_CEMODE.write(1);
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The control words that the stock firmware writes.
    #[test]
    fn control_words() {
        let on = INTERRUPT | START;
        assert_eq!(BURST_8 | (Unit::Word as u32) << 12 | on, 0x22109);
        assert_eq!(PACED | TO_PERIPHERAL | (Unit::Halfword as u32) << 12 | on, 0x554D);
        assert_eq!(PACED | FROM_PERIPHERAL | (Unit::Word as u32) << 12 | on, 0x698D);
        assert_eq!((burst(24), burst(12), burst(6)), (BURST_8, BURST_4, 0));
    }
}
