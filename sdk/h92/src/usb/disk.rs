//! The camera as a disk of the computer: the USB mass-storage class, bulk-only transport, with the SCSI commands that
//! computers send to a memory card.
//!
//! At high speed if the computer has it, at full speed if not. The blocks go by DMA, in parts: the card gives or takes one
//! while the other is on its way.
use super::composite::{Descriptors, Layout};
use super::{driver, identity, Bus, Speed, Usb};
use crate::card::{BlockError, Card, BLOCK};
use alloc::vec::Vec;
use usb_device::class_prelude::*;
use usb_device::control::{Recipient, RequestType};
use usb_device::device::UsbDevice;

/// Something made of blocks of 512 bytes, for [`Usb::disk`].
pub trait Blocks {
    type Error;
    /// How many there are. Asked before each command that needs it: an error means that there is no card just now.
    fn count(&mut self) -> Result<u32, Self::Error>;
    /// `to` is one or more whole blocks.
    fn read(&mut self, block: u32, to: &mut [u8]) -> Result<(), Self::Error>;
    fn write(&mut self, block: u32, from: &[u8]) -> Result<(), Self::Error>;
}
impl Blocks for Card {
    type Error = BlockError;
    fn count(&mut self) -> Result<u32, BlockError> {
        self.start().map(|c| c.blocks)
    }
    fn read(&mut self, block: u32, to: &mut [u8]) -> Result<(), BlockError> {
        self.read_blocks(block, to)
    }
    fn write(&mut self, block: u32, from: &[u8]) -> Result<(), BlockError> {
        self.write_blocks(block, from)
    }
}

/// The largest packet, that of high speed
const PACKET: usize = 512;
/// Blocks moved at once
const SOME: usize = 64;

/// Aligned for the DMA of the card and of USB, and to whole lines of the cache
#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct Block([u8; BLOCK]);

/// Two parts of the data. The DMA may still use them when a command ends half-way: they stay until the bus is left.
struct Parts([Vec<Block>; 2]);
impl Parts {
    fn new() -> Parts {
        Parts([(); 2].map(|_| alloc::vec![Block([0; BLOCK]); SOME]))
    }
    /// Where part `number` of the transfer goes, for `blocks`
    fn of(&mut self, number: usize, blocks: usize) -> &mut [u8] {
        let blocks = &mut self.0[number % 2][..blocks];
        // SAFETY: a `Block` is its bytes, without a gap
        unsafe { core::slice::from_raw_parts_mut(blocks.as_mut_ptr().cast(), blocks.len() * BLOCK) }
    }
}
/// The parts of a transfer of `blocks`: number, first block, how many
fn parts(blocks: u32) -> impl Iterator<Item = (usize, u32, usize)> {
    let start = (0..blocks).step_by(SOME).enumerate();
    start.map(move |(i, at)| (i, at, (blocks - at).min(SOME as u32) as usize))
}

/// Why a command stops half-way
#[derive(Debug, PartialEq, Eq)]
enum Halt {
    /// The computer has started again: a bus reset, or the reset of the class
    Restarted,
    /// The app wants its camera back
    Ended,
}

struct Class<'a> {
    interface: InterfaceNumber,
    to_computer: EndpointIn<'a, Bus>,
    from_computer: EndpointOut<'a, Bus>,
    restarted: bool,
}
impl UsbClass<Bus> for Class<'_> {
    fn reset(&mut self) {
        self.restarted = true;
    }
    fn control_in(&mut self, x: ControlIn<Bus>) {
        const GET_MAX_LUN: u8 = 0xFE;
        if self.ours(x.request()) && x.request().request == GET_MAX_LUN {
            let _ = x.accept_with(&[0]);
        }
    }
    fn control_out(&mut self, x: ControlOut<Bus>) {
        const RESET: u8 = 0xFF;
        if self.ours(x.request()) && x.request().request == RESET {
            self.restarted = true;
            // What is left of the command, before the computer sends the next one
            driver::cancel_long();
            let _ = self.from_computer.read(&mut [0; PACKET]);
            let _ = x.accept();
        }
    }
}
impl Class<'_> {
    fn describe(&self, d: &mut Descriptors) {
        let packet = match d.speed() {
            Speed::Full => 64,
            Speed::High => PACKET as u16,
        };
        // Mass storage, SCSI, bulk-only
        d.interface(u8::from(self.interface), 0, [8, 6, 0x50]);
        d.endpoint(&self.to_computer, packet, 0, &[]);
        d.endpoint(&self.from_computer, packet, 0, &[]);
    }
    fn ours(&self, r: &control::Request) -> bool {
        r.request_type == RequestType::Class
            && r.recipient == Recipient::Interface
            && r.index == u8::from(self.interface) as u16
    }
}

struct Link<'a, F> {
    device: UsbDevice<'a, Bus>,
    layout: Layout,
    class: Class<'a>,
    end: F,
}
impl<F: FnMut() -> bool> Link<'_, F> {
    /// Serves USB, and tries `f` until it has worked.
    fn until<T>(&mut self, mut f: impl FnMut(&mut Class) -> usb_device::Result<T>) -> Result<T, Halt> {
        loop {
            while self.device.poll(&mut [&mut self.layout, &mut self.class]) {}
            if self.class.restarted {
                return Err(Halt::Restarted);
            }
            if let Ok(v) = f(&mut self.class) {
                return Ok(v);
            }
            if (self.end)() {
                return Err(Halt::Ended);
            }
        }
    }
    fn send(&mut self, d: &[u8]) -> Result<(), Halt> {
        d.chunks(driver::bulk_packet()).try_for_each(|p| self.send_packet(p))
    }
    fn send_packet(&mut self, p: &[u8]) -> Result<(), Halt> {
        self.until(|c| c.to_computer.write(p)).map(|_| ())
    }
    fn receive_packet(&mut self, to: &mut [u8; PACKET]) -> Result<usize, Halt> {
        driver::accept_packet();
        self.until(|c| c.from_computer.read(to))
    }
    /// Sends whole blocks, once those before have gone. Comes back when they are on their way.
    ///
    /// # Safety
    /// They must stay as they are until the next call has come back, `sent` too, or the computer has started again, which
    /// gives the transfer up, or the bus is left.
    unsafe fn send_blocks(&mut self, d: &[u8]) -> Result<(), Halt> {
        // SAFETY: the caller's
        self.until(|_| unsafe { driver::send_long(d.as_ptr(), d.len()) })
    }
    /// Waits until the blocks have gone.
    fn sent(&mut self) -> Result<(), Halt> {
        self.until(|_| (!driver::long_active()).then_some(()).ok_or(UsbError::WouldBlock))
    }
    /// Lets whole blocks come. The computer must send as many.
    ///
    /// # Safety
    /// Nothing may use `to` until `received` has come back, or as for `send_blocks`.
    unsafe fn receive_blocks(&mut self, to: &mut [u8]) -> Result<(), Halt> {
        let (to, len) = (to.as_mut_ptr(), to.len());
        // SAFETY: the caller's
        self.until(|_| unsafe { driver::receive_long(to, len) })
    }
    /// Waits until they are there.
    fn received(&mut self) -> Result<(), Halt> {
        self.until(|_| driver::long_received().map(|_| ()).ok_or(UsbError::WouldBlock))
    }
}

/// What a command reports when it fails: sense key and additional code
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Sense(u8, u8);
const NO_CARD: Sense = Sense(2, 0x3A);
const READ_FAILED: Sense = Sense(3, 0x11);
const WRITE_FAILED: Sense = Sense(3, 0x0C);
const UNKNOWN_COMMAND: Sense = Sense(5, 0x20);
const OUT_OF_RANGE: Sense = Sense(5, 0x21);

/// The computer's command (command block wrapper)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Wrapper {
    tag: [u8; 4],
    /// Bytes that the computer will send or take
    length: usize,
    to_computer: bool,
    command: [u8; 16],
}
impl Wrapper {
    fn parse(d: &[u8]) -> Option<Wrapper> {
        let d: &[u8; 31] = d.try_into().ok()?;
        d.starts_with(b"USBC").then(|| Wrapper {
            tag: [d[4], d[5], d[6], d[7]],
            length: u32::from_le_bytes([d[8], d[9], d[10], d[11]]) as usize,
            to_computer: d[12] & 0x80 != 0,
            command: core::array::from_fn(|i| d[15 + i]),
        })
    }
    fn status(&self, moved: usize, failed: bool) -> [u8; 13] {
        let mut s = [0; 13];
        s[..4].copy_from_slice(b"USBS");
        s[4..8].copy_from_slice(&self.tag);
        s[8..12].copy_from_slice(&(self.length.saturating_sub(moved) as u32).to_le_bytes());
        s[12] = failed as u8;
        s
    }
}

/// What to do for a command
#[derive(Debug, PartialEq, Eq)]
enum Action {
    /// Nothing but the status
    Done,
    Answer([u8; 36], usize),
    /// First block, number of them
    Read(u32, u32),
    Write(u32, u32),
    /// The computer has ejected the disk
    Eject,
}

fn answer(d: &[u8]) -> Action {
    let mut a = [0; 36];
    a[..d.len()].copy_from_slice(d);
    Action::Answer(a, d.len())
}

/// Reads a SCSI command. `last` is what the one before reported, `count` the number of blocks.
fn plan(c: &[u8; 16], last: Sense, count: Option<u32>) -> Result<Action, Sense> {
    let block = u32::from_be_bytes([c[2], c[3], c[4], c[5]]);
    let blocks = u16::from_be_bytes([c[7], c[8]]) as u32;
    let inside = || {
        let end = block.checked_add(blocks).ok_or(OUT_OF_RANGE)?;
        let count = count.ok_or(NO_CARD)?;
        (end <= count).then_some(()).ok_or(OUT_OF_RANGE)
    };
    Ok(match c[0] {
        // TEST UNIT READY
        0x00 => count.map(|_| Action::Done).ok_or(NO_CARD)?,
        // REQUEST SENSE
        0x03 => {
            let mut a = [0; 18];
            (a[0], a[2], a[7], a[12]) = (0x70, last.0, 10, last.1);
            answer(&a)
        }
        // INQUIRY, but for its pages of details: a removable disk
        0x12 if c[1] & 1 == 0 => answer(b"\x00\x80\x04\x02\x1f\0\0\0H92 SDK Projector camera1.00"),
        // MODE SENSE, 6 and 10 bytes: nothing special, writing allowed
        0x1A => answer(&[3, 0, 0, 0]),
        0x5A => answer(&[0, 6, 0, 0, 0, 0, 0, 0]),
        // START STOP UNIT
        0x1B if c[4] & 3 == 2 => Action::Eject,
        // Also PREVENT REMOVAL, SYNCHRONIZE CACHE, VERIFY: nothing is kept back
        0x1B | 0x1E | 0x35 | 0x2F => Action::Done,
        // READ FORMAT CAPACITIES
        0x23 => {
            let n = count.ok_or(NO_CARD)?.to_be_bytes();
            answer(&[0, 0, 0, 8, n[0], n[1], n[2], n[3], 2, 0, 2, 0])
        }
        // READ CAPACITY: the last block
        0x25 => {
            let n = count.and_then(|n| n.checked_sub(1)).ok_or(NO_CARD)?.to_be_bytes();
            answer(&[n[0], n[1], n[2], n[3], 0, 0, 2, 0])
        }
        0x28 => inside().map(|_| Action::Read(block, blocks))?,
        0x2A => inside().map(|_| Action::Write(block, blocks))?,
        _ => return Err(UNKNOWN_COMMAND),
    })
}

impl<F: FnMut() -> bool> Link<'_, F> {
    /// One command, from its wrapper to its status. True when the disk is ejected.
    fn command(&mut self, disk: &mut impl Blocks, buffers: &mut Parts, sense: &mut Sense) -> Result<bool, Halt> {
        let mut packet = [0; PACKET];
        let n = self.receive_packet(&mut packet)?;
        let Some(w) = Wrapper::parse(&packet[..n]) else {
            // The computer resets the disk when no answer comes
            return Ok(false);
        };
        let count = disk.count().ok();
        let action = plan(&w.command, *sense, count);
        let ejected = action == Ok(Action::Eject);
        // What moved, and what went wrong
        let (moved, failure) = match action {
            Ok(Action::Answer(d, n)) if w.to_computer => {
                let n = n.min(w.length);
                self.send(&d[..n])?;
                (n, None)
            }
            Ok(Action::Read(first, blocks)) if w.to_computer => {
                self.read(disk, buffers, first, blocks.min((w.length / BLOCK) as u32))?
            }
            Ok(Action::Write(first, blocks)) if !w.to_computer => {
                self.write(disk, buffers, first, blocks.min((w.length / BLOCK) as u32))?
            }
            Ok(_) => (0, None),
            Err(e) => (0, Some(e)),
        };
        if w.to_computer {
            // Less than the computer wants ends with a short packet. The other way that the class allows is a stall,
            // which this controller handles by itself in ways that are not known well.
            if moved < w.length && moved.is_multiple_of(driver::bulk_packet()) {
                self.send_packet(&[])?;
            }
        } else {
            let mut taken = moved;
            while taken < w.length {
                let n = self.receive_packet(&mut packet)?;
                taken += n;
                if n < driver::bulk_packet() {
                    break;
                }
            }
        }
        *sense = failure.unwrap_or_default();
        self.send(&w.status(moved, failure.is_some()))?;
        Ok(ejected)
    }
    /// From the disk to the computer: how many bytes, and what went wrong.
    fn read(
        &mut self,
        disk: &mut impl Blocks,
        buffers: &mut Parts,
        first: u32,
        blocks: u32,
    ) -> Result<(usize, Option<Sense>), Halt> {
        let mut moved = 0;
        for (i, at, n) in parts(blocks) {
            // The other part is on its way meanwhile
            let part = buffers.of(i, n);
            if disk.read(first + at, part).is_err() {
                self.sent()?;
                return Ok((moved, Some(READ_FAILED)));
            }
            // SAFETY: this part is used again after the next one was sent, or this command is over
            unsafe { self.send_blocks(part)? };
            moved += part.len();
        }
        self.sent()?;
        Ok((moved, None))
    }
    /// From the computer to the disk: how many bytes came, and what went wrong. All of them are taken in any case.
    fn write(
        &mut self,
        disk: &mut impl Blocks,
        buffers: &mut Parts,
        first: u32,
        blocks: u32,
    ) -> Result<(usize, Option<Sense>), Halt> {
        let (mut moved, mut failure) = (0, None);
        let mut coming = parts(blocks);
        if let Some((i, _, n)) = coming.next() {
            // SAFETY: used again after `received`
            unsafe { self.receive_blocks(buffers.of(i, n))? };
        }
        for (i, at, n) in parts(blocks) {
            self.received()?;
            moved += n * BLOCK;
            // The next one comes while this one is written
            if let Some((i, _, n)) = coming.next() {
                // SAFETY: used again after the next `received`
                unsafe { self.receive_blocks(buffers.of(i, n))? };
            }
            if failure.is_none() && disk.write(first + at, buffers.of(i, n)).is_err() {
                failure = Some(WRITE_FAILED);
            }
        }
        Ok((moved, failure))
    }
}

/// Why [`Usb::disk`] came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskEnd {
    /// The computer has ejected the disk
    Ejected,
    /// `end` said so
    Asked,
    /// [`Usb::bus`] has given the socket away
    InUse,
}

impl Usb {
    /// Shows `disk` to the computer as a removable disk, until the computer ejects it or `end` gives true; it is asked all
    /// the time while there is nothing to do. The computer reads and **writes** the blocks as it likes: the app must not
    /// use the card's files meanwhile, nor keep what it knew of them.
    ///
    /// USB has high speed for that time if the computer has it. Takes 64 KiB of the heap.
    ///
    /// The link or the serial port, if there is one, goes for that time, and comes back after.
    pub fn disk(&mut self, disk: &mut impl Blocks, end: impl FnMut() -> bool) -> DiskEnd {
        let linked = super::composite::with(|_| ()).is_some();
        let serial = self.stop() && !linked;
        let Some(bus) = self.bus(Speed::High) else {
            return DiskEnd::InUse;
        };
        let class = Class {
            interface: bus.interface(),
            to_computer: bus.bulk(PACKET as u16),
            from_computer: bus.bulk(PACKET as u16),
            restarted: false,
        };
        let layout = Layout::new(Speed::High, [0; 3], |d| class.describe(d));
        // The data of a write come right after its command, and go another way than this one
        driver::one_packet_at_a_time(true);
        let mut buffers = Parts::new();
        let device = identity(&bus, "H92 projector camera").device_class(0).build();
        let mut link = Link {
            device,
            layout,
            class,
            end,
        };
        let mut sense = Sense::default();
        let why = loop {
            match link.command(disk, &mut buffers, &mut sense) {
                Ok(true) => break DiskEnd::Ejected,
                Ok(false) => {}
                Err(Halt::Ended) => break DiskEnd::Asked,
                Err(Halt::Restarted) => link.class.restarted = false,
            }
        };
        if why == DiskEnd::Ejected {
            // The status goes out before the link does
            crate::sleep(crate::Micros::from_millis(100));
        }
        super::disconnect();
        // Not before: the DMA may have used them until now
        drop(buffers);
        driver::one_packet_at_a_time(false);
        self.is_free();
        if linked {
            self.connect();
        } else if serial {
            self.serial();
        }
        why
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(start: &[u8]) -> [u8; 16] {
        core::array::from_fn(|i| start.get(i).copied().unwrap_or(0))
    }
    #[test]
    fn parts_of_a_transfer() {
        assert_eq!(parts(0).count(), 0);
        assert_eq!(parts(130).collect::<Vec<_>>(), [(0, 0, 64), (1, 64, 64), (2, 128, 2)]);
    }
    #[test]
    fn wrapper_and_status() {
        let mut d = b"USBC\x01\x02\x03\x04\x00\x02\0\0\x80\0\x0a\x28".to_vec();
        assert_eq!(Wrapper::parse(&d), None);
        d.resize(31, 0);
        let w = Wrapper::parse(&d).unwrap();
        assert_eq!((w.length, w.to_computer, w.command[0]), (512, true, 0x28));
        assert_eq!(&w.status(512, false), b"USBS\x01\x02\x03\x04\0\0\0\0\0");
        assert_eq!(&w.status(0, true), b"USBS\x01\x02\x03\x04\0\x02\0\0\x01");
    }
    #[test]
    fn commands() {
        let ok = Sense::default();
        let read = |block: u8, n: u8| plan(&command(&[0x28, 0, 0, 0, 0, block, 0, 0, n]), ok, Some(100));
        assert_eq!(read(90, 10), Ok(Action::Read(90, 10)));
        assert_eq!(read(90, 11), Err(OUT_OF_RANGE));
        let far = command(&[0x2A, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 2]);
        assert_eq!(plan(&far, ok, Some(100)), Err(OUT_OF_RANGE));
        assert_eq!(plan(&command(&[0]), ok, None), Err(NO_CARD));
        assert_eq!(plan(&command(&[0xF0]), ok, None), Err(UNKNOWN_COMMAND));
        assert_eq!(
            plan(&command(&[0x25]), ok, Some(256)),
            Ok(answer(&[0, 0, 0, 255, 0, 0, 2, 0]))
        );
        assert_eq!(plan(&command(&[0x1B, 0, 0, 0, 2]), ok, None), Ok(Action::Eject));
        assert!(matches!(plan(&command(&[0x12]), ok, None), Ok(Action::Answer(_, 36))));
        let Ok(Action::Answer(d, 18)) = plan(&command(&[3]), NO_CARD, None) else {
            panic!()
        };
        assert_eq!((d[2], d[12]), (2, 0x3A));
    }
}
