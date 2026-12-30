//! The camera as a disk of the computer: the USB mass-storage class, bulk-only transport, with the SCSI commands that
//! computers send to a memory card.
//!
//! The interrupt talks to the computer, and never waits for the card: [`Lent::step`] reads and writes the card in the app's
//! time. Two buffers go to and fro between them. While nothing is lent, the disk says that it has no medium.
use super::composite::{self, Descriptors, Function, Kept};
use super::{Bus, Speed, Usb};
use crate::card::{BlockError, Card, BLOCK};
use crate::{Instant, Micros};
use alloc::vec::Vec;
use gpcv2247f::usb::bulk_packet;
use usb_device::class_prelude::*;
use usb_device::control::{Recipient, RequestType};

/// Something made of blocks of 512 bytes, for [`Usb::lend`].
pub trait Blocks {
    type Error;
    /// How many there are. Asked a few times a second: an error means that there is no card just now.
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

/// Bytes moved at once between a buffer and the card
const SOME: usize = 16 * BLOCK;
/// The largest packet, at high speed
const PACKET: usize = 512;

/// Who works with a buffer. Its memory is away while the app does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Turn {
    #[default]
    App,
    Usb,
}
#[derive(Default)]
struct Buffer {
    memory: Vec<u8>,
    turn: Turn,
    /// Bytes that count; those that have gone to the computer
    len: usize,
    sent: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    /// The next command is waited for
    #[default]
    Command,
    Answer([u8; 36], usize),
    /// From the card to the computer; from the computer to the card
    Read,
    Write,
    /// So many bytes from the computer that nobody wants
    Refuse(usize),
    /// An empty packet ends an answer that is shorter than the computer thinks
    Short,
    Status,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Work {
    Read,
    Write,
    /// To be written, but something went wrong before
    Leave,
}
/// What the app has to do for the disk
struct Job {
    work: Work,
    /// The command that it is for, since the computer may begin again meanwhile
    command: u32,
    buffer: usize,
    memory: Vec<u8>,
    block: u32,
    len: usize,
}

pub(crate) struct Disk {
    interface: u8,
    to_computer: EndpointIn<'static, Bus>,
    from_computer: EndpointOut<'static, Bus>,
    kept: Kept,
    /// The number of blocks, while a disk is lent
    count: Option<u32>,
    /// The computer must hear that it is not the disk of before
    changed: bool,
    ejected: bool,
    sense: Sense,
    stage: Stage,
    command: u32,
    wrapper: Wrapper,
    failure: Option<Sense>,
    /// The next block for the app, and how many it has to move
    block: u32,
    blocks: u32,
    /// Bytes that the computer has sent or taken, those that the status counts, and those that are still to come
    passed: usize,
    moved: usize,
    to_come: usize,
    buffers: [Buffer; 2],
    /// The buffer that each side uses next
    usb: usize,
    app: usize,
}

/// What a command reports when it fails: sense key and additional code
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Sense(u8, u8);
const NO_CARD: Sense = Sense(2, 0x3A);
const CHANGED: Sense = Sense(6, 0x28);
const READ_FAILED: Sense = Sense(3, 0x11);
const WRITE_FAILED: Sense = Sense(3, 0x0C);
const UNKNOWN_COMMAND: Sense = Sense(5, 0x20);
const OUT_OF_RANGE: Sense = Sense(5, 0x21);

/// The computer's command (command block wrapper)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

impl Disk {
    pub fn new(bus: &'static UsbBusAllocator<Bus>) -> Disk {
        // The most at full speed; the descriptors have the size for each speed
        let size = 64;
        Disk {
            interface: 0,
            to_computer: bus.bulk(size),
            from_computer: bus.bulk(size),
            kept: Kept::default(),
            count: None,
            changed: false,
            ejected: false,
            sense: Sense::default(),
            stage: Stage::default(),
            command: 0,
            wrapper: Wrapper::default(),
            failure: None,
            block: 0,
            blocks: 0,
            passed: 0,
            moved: 0,
            to_come: 0,
            buffers: Default::default(),
            usb: 0,
            app: 0,
        }
    }
    fn is_ours(&self, r: &control::Request) -> bool {
        (r.request_type, r.recipient) == (RequestType::Class, Recipient::Interface) && r.index == self.interface as u16
    }
    /// The computer begins again.
    fn restart(&mut self) {
        self.stage = Stage::Command;
        self.command = self.command.wrapping_add(1);
    }

    fn begin(&mut self, w: Wrapper) {
        self.restart();
        self.wrapper = w;
        (self.passed, self.moved, self.to_come, self.failure) = (0, 0, 0, None);
        const INQUIRY: u8 = 0x12;
        const REQUEST_SENSE: u8 = 3;
        let anyway = [INQUIRY, REQUEST_SENSE].contains(&w.command[0]);
        let action = if self.changed && self.count.is_some() && !anyway {
            self.changed = false;
            Err(CHANGED)
        } else {
            plan(&w.command, self.sense, self.count)
        };
        let blocks = |n: u32| n.min((w.length / BLOCK) as u32);
        self.stage = match action {
            Ok(Action::Answer(d, n)) if w.to_computer => Stage::Answer(d, n.min(w.length)),
            Ok(Action::Read(first, n)) if w.to_computer => {
                (self.block, self.blocks) = (first, blocks(n));
                self.give_buffers(Turn::App);
                Stage::Read
            }
            Ok(Action::Write(first, n)) if !w.to_computer => {
                (self.block, self.blocks) = (first, blocks(n));
                self.to_come = self.blocks as usize * BLOCK;
                self.give_buffers(Turn::Usb);
                Stage::Write
            }
            Ok(action) => {
                self.ejected |= action == Action::Eject;
                self.after_data()
            }
            Err(e) => {
                self.failure = Some(e);
                self.after_data()
            }
        };
    }
    fn give_buffers(&mut self, turn: Turn) {
        (self.usb, self.app) = (0, 0);
        for b in &mut self.buffers {
            (b.turn, b.len, b.sent) = (turn, 0, 0);
        }
    }
    /// What comes once all data that count have moved
    fn after_data(&self) -> Stage {
        let left = self.wrapper.length.saturating_sub(self.passed);
        match self.wrapper.to_computer {
            // The other way that the class allows is a stall, which this controller handles by itself in ways that are
            // not known well
            true if left > 0 && self.passed.is_multiple_of(bulk_packet()) => Stage::Short,
            false if left > 0 => Stage::Refuse(left),
            _ => Stage::Status,
        }
    }

    /// Does what can be done now. Whether there may be more.
    fn go_on(&mut self) -> bool {
        match self.stage {
            Stage::Command => {
                let mut packet = [0; PACKET];
                let Ok(n) = self.from_computer.read(&mut packet) else {
                    return false;
                };
                // The computer resets the disk when no answer comes
                if let Some(w) = Wrapper::parse(&packet[..n]) {
                    self.begin(w);
                }
                true
            }
            Stage::Answer(d, n) => {
                let sent = n == 0 || self.to_computer.write(&d[..n]).is_ok();
                if sent {
                    (self.passed, self.moved) = (n, n);
                    self.stage = self.after_data();
                }
                sent
            }
            Stage::Read => self.send(),
            Stage::Write => self.receive(),
            Stage::Refuse(left) => {
                let mut packet = [0; PACKET];
                let Ok(n) = self.from_computer.read(&mut packet) else {
                    return false;
                };
                self.stage = match left.saturating_sub(n) {
                    left if left > 0 && n == bulk_packet() => Stage::Refuse(left),
                    _ => Stage::Status,
                };
                true
            }
            Stage::Short => {
                let sent = self.to_computer.write(&[]).is_ok();
                if sent {
                    self.stage = Stage::Status;
                }
                sent
            }
            Stage::Status => {
                let status = self.wrapper.status(self.moved, self.failure.is_some());
                let sent = self.to_computer.write(&status).is_ok();
                if sent {
                    self.sense = self.failure.unwrap_or_default();
                    self.stage = Stage::Command;
                }
                sent
            }
        }
    }
    fn send(&mut self) -> bool {
        let b = &mut self.buffers[self.usb];
        if b.turn == Turn::App {
            // With nothing left for the app either, all has gone
            if self.blocks == 0 {
                self.stage = self.after_data();
            }
            return self.blocks == 0;
        }
        let end = b.len.min(b.sent + bulk_packet());
        if self.to_computer.write(&b.memory[b.sent..end]).is_err() {
            return false;
        }
        self.passed += end - b.sent;
        self.moved = self.passed;
        b.sent = end;
        if end == b.len {
            b.turn = Turn::App;
            self.usb ^= 1;
        }
        true
    }
    fn receive(&mut self) -> bool {
        if self.to_come == 0 {
            let done = self.buffers.iter().all(|b| b.turn == Turn::Usb);
            if done {
                self.stage = self.after_data();
            }
            return done;
        }
        let b = &mut self.buffers[self.usb];
        // The memory may still be with the app, for a command of before
        if b.turn == Turn::App || b.memory.is_empty() {
            return false;
        }
        let mut packet = [0; PACKET];
        let Ok(n) = self.from_computer.read(&mut packet) else {
            return false;
        };
        let part = n.min(self.to_come);
        b.memory[b.len..b.len + part].copy_from_slice(&packet[..part]);
        b.len += part;
        self.passed += n;
        self.to_come -= part;
        if n < bulk_packet() {
            // The computer has no more, whatever it said
            self.to_come = 0;
        }
        if self.to_come == 0 || b.len == SOME {
            b.turn = Turn::App;
            self.usb ^= 1;
        }
        true
    }

    /// The app asks for work.
    fn job(&mut self) -> Option<Job> {
        let work = match self.stage {
            Stage::Read if self.blocks > 0 => Work::Read,
            Stage::Write if self.failure.is_some() => Work::Leave,
            Stage::Write => Work::Write,
            _ => return None,
        };
        let b = &mut self.buffers[self.app];
        if b.turn == Turn::Usb || b.memory.is_empty() {
            return None;
        }
        Some(Job {
            work,
            command: self.command,
            buffer: self.app,
            memory: core::mem::take(&mut b.memory),
            block: self.block,
            len: match work {
                Work::Read => SOME.min(self.blocks as usize * BLOCK),
                _ => b.len,
            },
        })
    }
    fn done(&mut self, job: Job, worked: bool) {
        let b = &mut self.buffers[job.buffer];
        b.memory = job.memory;
        if job.command != self.command {
            return;
        }
        let blocks = (job.len / BLOCK) as u32;
        self.block += blocks;
        self.blocks = self.blocks.saturating_sub(blocks);
        match job.work {
            Work::Read if !worked => {
                // The buffer stays with the app, and what is in the other one goes out
                (self.failure, self.blocks) = (Some(READ_FAILED), 0);
                return;
            }
            Work::Write if !worked => self.failure = Some(WRITE_FAILED),
            Work::Write => self.moved += job.len,
            Work::Read | Work::Leave => {}
        }
        (b.turn, b.sent) = (Turn::Usb, 0);
        b.len = if job.work == Work::Read { job.len } else { 0 };
        self.app ^= 1;
    }
    fn set_count(&mut self, count: Option<u32>) {
        if count != self.count {
            (self.count, self.changed) = (count, true);
        }
    }
    /// Nothing is lent any more: a command that is under way fails.
    fn take_back(&mut self) -> [Buffer; 2] {
        self.set_count(None);
        if matches!(self.stage, Stage::Read | Stage::Write) {
            (self.failure, self.blocks, self.to_come) = (Some(NO_CARD), 0, 0);
            self.stage = self.after_data();
        }
        core::mem::take(&mut self.buffers)
    }
}
impl UsbClass<Bus> for Disk {
    fn reset(&mut self) {
        self.restart();
    }
    fn control_in(&mut self, x: ControlIn<Bus>) {
        const GET_MAX_LUN: u8 = 0xFE;
        if self.is_ours(x.request()) && x.request().request == GET_MAX_LUN {
            self.kept.answer(x, [0].into());
        }
    }
    fn control_out(&mut self, x: ControlOut<Bus>) {
        const RESET: u8 = 0xFF;
        if self.is_ours(x.request()) && x.request().request == RESET {
            self.restart();
            let _ = x.accept();
        }
    }
}
impl Function for Disk {
    fn interfaces(&self) -> u8 {
        1
    }
    fn place(&mut self, first: u8) {
        self.interface = first;
    }
    fn describe(&self, d: &mut Descriptors) {
        let size = match d.speed() {
            Speed::Full => 64,
            Speed::High => 512,
        };
        // Mass storage, SCSI, bulk-only
        d.interface(self.interface, 0, [8, 6, 0x50]);
        d.endpoint(&self.to_computer, size, 0, &[]);
        d.endpoint(&self.from_computer, size, 0, &[]);
    }
    fn setting(&mut self, _: &Bus, _: u8, _: u8) {
        // A new configuration
        self.restart();
    }
    fn work(&mut self, _: &Bus) {
        while self.go_on() {}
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

/// How often a card that comes or goes is looked for
const LOOK: Micros = Micros::from_millis(250);

/// A disk that the computer has, from [`Usb::lend`]. It has it until this is dropped: then the computer is told that there
/// is no medium. Drop it only once the computer has ejected the disk, or is gone, or the owner insists: the computer
/// may have more to write.
pub struct Lent<'a, B: Blocks> {
    usb: &'a mut Usb,
    disk: &'a mut B,
    looked: Instant,
}
impl<B: Blocks> Lent<'_, B> {
    /// Reads or writes a piece of the disk, if the computer wants one: to be called again and again. False once the
    /// computer has ejected the disk.
    pub fn step(&mut self) -> bool {
        if let Some(mut job) = composite::with(|d| d.functions.disk.job()).flatten() {
            let part = &mut job.memory[..job.len];
            let worked = match job.work {
                _ if part.is_empty() => true,
                _ if part.len() % BLOCK != 0 => false,
                Work::Read => self.disk.read(job.block, part).is_ok(),
                Work::Write => self.disk.write(job.block, part).is_ok(),
                Work::Leave => false,
            };
            composite::with(|d| {
                d.functions.disk.done(job, worked);
                d.serve();
            });
        } else if self.looked.elapsed() >= LOOK {
            self.looked = Instant::now();
            let count = self.disk.count().ok();
            composite::with(|d| d.functions.disk.set_count(count));
        }
        // The status of the command goes first
        let ejected = composite::with(|d| d.functions.disk.ejected && d.functions.disk.stage == Stage::Command);
        ejected != Some(true)
    }
    /// For [`Usb::webcam`] and the text of the link, while the disk is lent.
    pub fn usb(&mut self) -> &mut Usb {
        self.usb
    }
}
impl<B: Blocks> Drop for Lent<'_, B> {
    fn drop(&mut self) {
        // The memory is freed out here
        drop(composite::with(|d| d.functions.disk.take_back()));
    }
}

impl Usb {
    /// Lends `disk` to the computer as a removable disk, beside the webcam and the link; connects first if that was not
    /// done. The computer reads and **writes** the blocks as it likes: the app must not keep what it knew of the card's
    /// files. `None` if [`Usb::bus`] has given the socket away.
    ///
    /// ```ignore
    /// let mut lent = h.usb.lend(&mut h.card).unwrap();
    /// while lent.step() {
    ///     lent.usb().webcam(&mut h.sensor, &mut h.i2c)?;
    /// }
    /// ```
    pub fn lend<'a, B: Blocks>(&'a mut self, disk: &'a mut B) -> Option<Lent<'a, B>> {
        if !self.try_connect() {
            return None;
        }
        let buffers = [(); 2].map(|_| Buffer {
            memory: alloc::vec![0; SOME],
            ..Buffer::default()
        });
        let count = disk.count().ok();
        composite::with(|d| {
            let d = &mut d.functions.disk;
            (d.buffers, d.ejected) = (buffers, false);
            // The same card may have other files now
            (d.count, d.changed) = (count, true);
        });
        Some(Lent {
            usb: self,
            disk,
            looked: Instant::now(),
        })
    }

    /// Lends `disk` ([`Usb::lend`]) until the computer ejects it or `end` gives true; it is asked all the time. If the
    /// camera was not connected before, it leaves the bus after.
    ///
    /// The serial port, if there is one, goes for that time, and comes back after.
    pub fn disk(&mut self, disk: &mut impl Blocks, mut end: impl FnMut() -> bool) -> DiskEnd {
        let was_connected = composite::with(|_| ()).is_some();
        let serial = !was_connected && self.stop();
        let Some(mut lent) = self.lend(disk) else {
            return DiskEnd::InUse;
        };
        let why = loop {
            if !lent.step() {
                break DiskEnd::Ejected;
            }
            if end() {
                break DiskEnd::Asked;
            }
        };
        if why == DiskEnd::Ejected {
            // The status goes out before the link does
            crate::sleep(Micros::from_millis(100));
        }
        drop(lent);
        if !was_connected {
            self.stop();
        }
        if serial {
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
