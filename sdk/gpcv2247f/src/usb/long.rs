//! Long transfers on endpoints 1 and 2, moved by the controller's DMA: much of the memory at once, without the processor.
//! They follow the stock firmware's steps (`0x5D00C`, `0x5D1BC`), which it uses at high speed too.
//!
//! The classes of `usb_device` hold endpoints and not the bus, and there is one controller: so these are functions.
use super::{empty_dma, stop_bulk, BULK_SENT, DMA_LENGTH_WRITABLE, FLUSH, IN_ON, OUT_ON};
use crate::cache;
use crate::mem::{low_address, SDRAM_SIZE};
use crate::reg::Reg;
use crate::regs::usb::*;
use core::cell::Cell;
use critical_section::Mutex;
use usb_device::{Result, UsbError};

/// Lengths are multiples of this at either speed: the stock firmware and the BootROM use no others.
pub const LONG_UNIT: usize = 512;
/// The most in one transfer: the length has 24 bits
const LONGEST: usize = 0xFF_FFFF;

const START: u32 = 1 << 31;
const TO_MEMORY: u32 = 1 << 28;
/// RDLCIF_UDLC: the computer has taken all that the DMA had to send
const SENT: u32 = 1 << 15;
/// RUDC_IRQ_FLAG: all is in the memory
const RECEIVED: u32 = 1 << 25;
/// USB_160: the DMA channel is that of endpoint 5
const FOR_ENDPOINT_5: u32 = 1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    None,
    In,
    Out,
}
#[derive(Clone, Copy)]
struct State {
    way: Way,
    address: u32,
    length: usize,
    /// Set by the end of a transfer from the computer, until asked for
    received: Option<usize>,
    /// A packet waits on endpoint 2 for `UsbBus::read`
    unread: bool,
    one_at_a_time: bool,
    /// The next packet may come, if they come one at a time
    accepted: bool,
    /// The driver must look whether endpoint 2 can listen
    look: bool,
}
const NOTHING: State = State {
    way: Way::None,
    address: 0,
    length: 0,
    received: None,
    unread: false,
    one_at_a_time: false,
    accepted: true,
    look: false,
};
static STATE: Mutex<Cell<State>> = Mutex::new(Cell::new(NOTHING));

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    critical_section::with(|cs| {
        let mut s = STATE.borrow(cs).get();
        let r = f(&mut s);
        STATE.borrow(cs).set(s);
        r
    })
}

/// Sends `length` bytes on endpoint 1, as packets of the largest size. Its end is reported as that of one packet:
/// `endpoint_in_complete`. No empty packet follows.
///
/// # Errors
/// `WouldBlock` while something else is on its way on endpoint 1 or 2, a packet that has come there waits to be read, or a
/// picture is on its way on endpoint 5. `Unsupported` if the length is not a multiple of [`LONG_UNIT`], or the memory not
/// in the SDRAM at a multiple of 4.
///
/// # Safety
/// The memory must stay as it is until the end, a bus reset, [`cancel_long`] or [`super::disconnect`].
pub unsafe fn send_long(from: *const u8, length: usize) -> Result<()> {
    check(from, length)?;
    with(|s| {
        s.take_queue()?;
        cache::drain();
        USB_160.clear(FOR_ENDPOINT_5);
        REP12_CTRL.set(FLUSH);
        REP12_CTRL.set(IN_ON);
        RUDC_AS_CTRL.set(1);
        RUDC_EP12DA.write(low_address(from));
        RUDC_EP12DMA.write(DMA_LENGTH_WRITABLE);
        RUDC_EP12DMA.set(length as u32);
        RUDC_EP12DMA.clear(TO_MEMORY);
        RDLCIF_UDLC.write(SENT);
        RDLCIE_UDLC.set(SENT);
        RUDC_EP12DMA.set(START);
        (s.way, s.length) = (Way::In, length);
        Ok(())
    })
}

/// Takes `length` bytes from endpoint 2 into the memory. Its end is reported by `endpoint_out`, and [`long_received`].
/// The next one follows without a gap if it is asked for there; else packets come as before.
///
/// The computer must send all of it: what a shorter transfer does is not known. A class whose computer sends the data
/// right after a command asks for [`one_packet_at_a_time`] first.
///
/// # Errors
/// As for [`send_long`].
///
/// # Safety
/// Nothing else may use the memory until the end, a bus reset, [`cancel_long`] or [`super::disconnect`].
pub unsafe fn receive_long(to: *mut u8, length: usize) -> Result<()> {
    check(to, length)?;
    with(|s| {
        s.take_queue()?;
        USB_160.clear(FOR_ENDPOINT_5);
        empty_dma();
        REP12_CTRL.set(FLUSH);
        RUDC_AS_CTRL.set(1);
        RUDC_EP12DA.write(low_address(to));
        RUDC_EP12DMA.set(length as u32);
        RUDC_EP12DMA.set(TO_MEMORY);
        RUDC_IRQ_FLAG.write(RECEIVED);
        RUDC_IRQ_ENABLE.set(RECEIVED);
        RUDC_EP12DMA.set(START);
        REP12_CTRL.set(OUT_ON);
        (s.way, s.address, s.length) = (Way::Out, low_address(to), length);
        s.received = None;
        Ok(())
    })
}

/// The length of the transfer that [`receive_long`] has finished, once.
pub fn long_received() -> Option<usize> {
    with(|s| s.received.take())
}

/// A long transfer runs, one way or the other.
pub fn long_active() -> bool {
    with(|s| s.way != Way::None)
}

/// How many bytes the DMA has still to move, as its register says
pub fn long_left() -> usize {
    RUDC_EP12DMA.read() as usize & LONGEST
}

/// Gives up the transfer that runs, if any. How many bytes the DMA had still to move: those of the last packets may
/// be lost.
pub fn cancel_long() -> usize {
    with(|s| {
        if s.way == Way::None {
            return 0;
        }
        let left = RUDC_EP12DMA.read() as usize & LONGEST;
        RDLCIE_UDLC.clear(SENT);
        RUDC_IRQ_ENABLE.clear(RECEIVED);
        stop_bulk();
        empty_dma();
        (s.way, s.look) = (Way::None, true);
        left
    })
}

/// With `on`, endpoint 2 lets one packet in after each call of [`accept_packet`], and the first after a configuration;
/// the computer waits meanwhile. Without, as after a start, one follows the other.
pub fn one_packet_at_a_time(on: bool) {
    with(|s| (s.one_at_a_time, s.accepted, s.look) = (on, false, true))
}
/// Lets one packet in on endpoint 2, as soon as nothing else is on its way.
pub fn accept_packet() {
    with(|s| (s.accepted, s.look) = (true, true))
}

fn check<T>(p: *const T, length: usize) -> Result<()> {
    let good = length.is_multiple_of(LONG_UNIT) && (LONG_UNIT..=LONGEST).contains(&length);
    // The DMA is only known to reach the SDRAM, which appears at three addresses. A pointer of the tests' computer is
    // none of them
    let place = match p as usize {
        a @ 0x2000_0000..0x2080_0000 => a - 0x2000_0000,
        a @ 0xA000_0000..0xA080_0000 => a - 0xA000_0000,
        a => a,
    };
    let inside = place + length <= SDRAM_SIZE as usize && place.is_multiple_of(4);
    (good && inside).then_some(()).ok_or(UsbError::Unsupported)
}

impl State {
    /// Stops both endpoints, if nothing is on its way on them or on the DMA channel.
    fn take_queue(&self) -> Result<()> {
        let picture = USB_160.any(FOR_ENDPOINT_5) && RUDC_EP12DMA.any(START);
        if self.way != Way::None || self.unread || RDLCIE_UDLC.any(BULK_SENT) || picture {
            return Err(UsbError::WouldBlock);
        }
        super::stop_listening()
    }
}

// For the driver

/// A packet has come for `UsbBus::read`, or was read.
pub(super) fn unread(there: bool) {
    with(|s| {
        s.unread = there;
        s.accepted &= !there;
    })
}
/// Whether endpoint 2 may let a packet in now
pub(super) fn may_listen() -> bool {
    with(|s| s.way == Way::None && (!s.one_at_a_time || s.accepted))
}
/// Whether something has changed for endpoint 2 since the last call
pub(super) fn look() -> bool {
    with(|s| core::mem::take(&mut s.look))
}
/// After a bus reset, a new configuration, or a disconnection: nothing runs any more.
pub(super) fn forget() {
    with(|s| {
        *s = State {
            one_at_a_time: s.one_at_a_time,
            ..NOTHING
        }
    })
}
/// The transfers that have ended: to the computer, from it
pub(super) fn events() -> (bool, bool) {
    let ended = |flags: Reg, enabled: Reg, flag| {
        let up = flags.read() & enabled.read() & flag != 0;
        if up {
            enabled.clear(flag);
            flags.write(flag);
            stop_bulk();
        }
        up
    };
    with(|s| {
        let sent = s.way == Way::In && ended(RDLCIF_UDLC, RDLCIE_UDLC, SENT);
        let received = s.way == Way::Out && ended(RUDC_IRQ_FLAG, RUDC_IRQ_ENABLE, RECEIVED);
        if received {
            cache::invalidate(s.address as *const u8, s.length);
            s.received = Some(s.length);
        }
        if sent || received {
            (s.way, s.look) = (Way::None, true);
        }
        (sent, received)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_the_dma_takes() {
        let at = |a: usize, n| check(a as *const u8, n).is_ok();
        assert!(at(0x10_0000, 512) && at(0x2010_0000, 1024) && at(0xA010_0004, 0x8000));
        // Length, alignment, on-chip memory, over the end
        assert!(!at(0x10_0000, 0) && !at(0x10_0000, 64) && !at(0x10_0000, 513));
        assert!(!at(0x10_0002, 512) && !at(0xF800_0000, 512) && !at(0x7F_FF00, 512));
    }
}
