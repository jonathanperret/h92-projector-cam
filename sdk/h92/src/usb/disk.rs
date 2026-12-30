//! The camera as a disk of the computer: the USB mass-storage class, bulk-only transport, with the SCSI commands that
//! computers send to a memory card.
use super::{identity, Bus, Speed, Usb};
use crate::card::{BlockError, Card, BLOCK};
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

const PACKET: usize = 64;
/// Blocks moved at once
const SOME: usize = 16;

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
    fn get_configuration_descriptors(&self, w: &mut DescriptorWriter) -> usb_device::Result<()> {
        // Mass storage, SCSI, bulk-only
        w.interface(self.interface, 8, 6, 0x50)?;
        w.endpoint(&self.to_computer)?;
        w.endpoint(&self.from_computer)
    }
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
            let _ = x.accept();
        }
    }
}
impl Class<'_> {
    fn ours(&self, r: &control::Request) -> bool {
        r.request_type == RequestType::Class
            && r.recipient == Recipient::Interface
            && r.index == u8::from(self.interface) as u16
    }
}

struct Link<'a, F> {
    device: UsbDevice<'a, Bus>,
    class: Class<'a>,
    end: F,
}
impl<F: FnMut() -> bool> Link<'_, F> {
    /// Serves USB, and tries `f` until it has worked.
    fn until<T>(&mut self, mut f: impl FnMut(&mut Class) -> usb_device::Result<T>) -> Result<T, Halt> {
        loop {
            while self.device.poll(&mut [&mut self.class]) {}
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
        d.chunks(PACKET).try_for_each(|p| self.send_packet(p))
    }
    fn send_packet(&mut self, p: &[u8]) -> Result<(), Halt> {
        self.until(|c| c.to_computer.write(p)).map(|_| ())
    }
    /// Fills `to`, or less if a short packet comes.
    fn receive(&mut self, to: &mut [u8]) -> Result<usize, Halt> {
        let mut n = 0;
        while n < to.len() {
            let mut packet = [0; PACKET];
            let got = self.until(|c| c.from_computer.read(&mut packet))?;
            let part = got.min(to.len() - n);
            to[n..n + part].copy_from_slice(&packet[..part]);
            n += part;
            if got < PACKET {
                break;
            }
        }
        Ok(n)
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
    fn command(&mut self, disk: &mut impl Blocks, sense: &mut Sense) -> Result<bool, Halt> {
        let mut wrapper = [0; PACKET];
        let n = self.until(|c| c.from_computer.read(&mut wrapper))?;
        let Some(w) = Wrapper::parse(&wrapper[..n]) else {
            // The computer resets the disk when no answer comes
            return Ok(false);
        };
        let count = disk.count().ok();
        let action = plan(&w.command, *sense, count);
        let ejected = action == Ok(Action::Eject);
        let mut buffer = alloc::vec![0; SOME * BLOCK];
        // What moved; what the status counts; what went wrong
        let (mut moved, mut failure) = (0, None);
        match action {
            Ok(Action::Answer(d, n)) if w.to_computer => {
                moved = n.min(w.length);
                self.send(&d[..moved])?;
            }
            Ok(Action::Read(first, blocks)) if w.to_computer => {
                let blocks = blocks.min((w.length / BLOCK) as u32);
                for at in (0..blocks).step_by(SOME) {
                    let part = &mut buffer[..(blocks - at).min(SOME as u32) as usize * BLOCK];
                    if disk.read(first + at, part).is_err() {
                        failure = Some(READ_FAILED);
                        break;
                    }
                    self.send(part)?;
                    moved += part.len();
                }
            }
            Ok(Action::Write(first, blocks)) if !w.to_computer => {
                let blocks = blocks.min((w.length / BLOCK) as u32);
                for at in (0..blocks).step_by(SOME) {
                    let part = &mut buffer[..(blocks - at).min(SOME as u32) as usize * BLOCK];
                    let n = self.receive(part)?;
                    moved += n;
                    if n < part.len() || disk.write(first + at, part).is_err() {
                        failure = Some(WRITE_FAILED);
                        break;
                    }
                }
            }
            Ok(_) => {}
            Err(e) => failure = Some(e),
        }
        if w.to_computer {
            // Less than the computer wants ends with a short packet. The other way that the class allows is a stall,
            // which this controller handles by itself in ways that are not known well.
            if moved < w.length && moved % PACKET == 0 {
                self.send_packet(&[])?;
            }
        } else {
            let mut taken = moved;
            while taken < w.length {
                let n = (w.length - taken).min(buffer.len());
                match self.receive(&mut buffer[..n])? {
                    0 => break,
                    n => taken += n,
                }
            }
        }
        *sense = failure.unwrap_or_default();
        self.send(&w.status(moved, failure.is_some()))?;
        Ok(ejected)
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
    /// The link or the serial port, if there is one, goes for that time, and comes back after.
    pub fn disk(&mut self, disk: &mut impl Blocks, end: impl FnMut() -> bool) -> DiskEnd {
        let linked = super::composite::with(|_| ()).is_some();
        let serial = self.stop() && !linked;
        let Some(bus) = self.bus(Speed::Full) else {
            return DiskEnd::InUse;
        };
        let class = Class {
            interface: bus.interface(),
            to_computer: bus.bulk(PACKET as u16),
            from_computer: bus.bulk(PACKET as u16),
            restarted: false,
        };
        let device = identity(&bus, "H92 projector camera").device_class(0).build();
        let mut link = Link { device, class, end };
        let mut sense = Sense::default();
        let why = loop {
            match link.command(disk, &mut sense) {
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
