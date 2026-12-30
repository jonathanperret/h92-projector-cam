//! The memory card: SD cards of 2 GB and less (SDSC) and above (SDHC, SDXC), in blocks of 512 bytes (`soc/sd.md`).
//!
//! A driver that polls: a call returns when the card is done, or when a time limit is over. What was in the controller
//! and in the card before [`Sdc::start`] does not matter: a transfer that the stock firmware left open is ended first.
//!
//! The order of the commands and the waits are those of the stock firmware, which works with real cards.
use crate::dma::{Channel, Request, Unit};
use crate::regs::sdc::*;
use crate::time::{sleep, wait_until, Instant, Micros};
use crate::{cache, clock, peripherals, TimedOut};

pub const BLOCK: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Nothing answers in the slot
    NoCard,
    /// The card that was started does not answer any more: taken out, or changed
    Gone,
    /// It answers, but is not an SD memory card that works at 3.3 V
    Unusable,
    /// The card or the controller took longer than it may
    TimedOut,
    /// Data or an answer came with a wrong check code, several times
    Damaged,
    /// The card refused, with these error bits of its status
    Refused(u32),
    /// Blocks beyond the end of the card
    OutOfRange,
}
impl From<TimedOut> for Error {
    fn from(_: TimedOut) -> Error {
        Error::TimedOut
    }
}

/// How many data wires join the card to the chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wires {
    One,
    Four,
}

/// What a card says of itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    /// Size in blocks of 512 bytes
    pub blocks: u32,
    /// SDHC or SDXC: addresses count blocks, not bytes
    pub high_capacity: bool,
    /// The card's clock in use, in Hz
    pub clock: u32,
    /// Its identification (CID), as sent, without the last byte: maker, name, serial number
    pub id: [u8; 15],
    rca: u32,
}

// R_SDC_CMMAND
const STOP: u32 = 1 << 6;
const GO: u32 = 1 << 7;
const DATA: u32 = 1 << 8;
const OUT: u32 = 1 << 9;
const SEVERAL: u32 = 1 << 10;
const CLOCKS: u32 = 1 << 11;
const R1: u32 = 1 << 12;
const R2: u32 = 2 << 12;
const R3: u32 = 3 << 12;
const R6: u32 = 6 << 12;
const R1B: u32 = 7 << 12;

// R_SDC_STATUS
const BUSY: u32 = 1;
const CARD_BUSY: u32 = 1 << 1;
const COMMAND_OVER: u32 = 1 << 2;
const RESPONSE: u32 = 1 << 6;
const DATA_WAITING: u32 = 1 << 7;
const ROOM: u32 = 1 << 8;
const NO_ANSWER: u32 = 1 << 9;
const BAD_DATA: u32 = 1 << 10;
/// Wrong number in the answer, wrong check code, no answer
const ERRORS: u32 = 1 << 4 | 1 << 5 | NO_ANSWER;
const ALL: u32 = 0xFFFF;

// R_SDC_CTRL
const FOUR_WIRES: u32 = 1 << 8;
const DMA: u32 = 1 << 9;
const ON: u32 = 1 << 11;

/// Error bits of the card's status that concern the data (SD specification, Card Status): address, block length, write
/// protection, card locked, error correction, controller, unknown. Not those of a command before.
const REFUSALS: u32 = 0x6638_0000;
/// Its state, and the one of a selected card that does nothing
const STATE: u32 = 0xF << 9;
const TRANSFER: u32 = 4 << 9;
const READY_FOR_DATA: u32 = 1 << 8;
/// CMD55's answer: the next command is taken as an application command
const APP: u32 = 1 << 5;

const SLOW: u32 = 400_000;
const NORMAL: u32 = 25_000_000;
const HIGH: u32 = 50_000_000;

/// For a command and its answer
const SHORT: Micros = Micros::from_millis(20);
/// For a card that is busy; the stock firmware's limit. The specification allows 0.5 s.
const READY: Micros = Micros::from_millis(2500);
const START: Micros = Micros::from_millis(1000);
/// The most blocks in one command: half a MiB
const MOST: usize = 1024;
const ATTEMPTS: u32 = 3;
const BOUNCE: usize = 8;

/// Memory for buffers that DMA cannot use as they are.
#[repr(C, align(16))]
struct Bounce([u8; BOUNCE * BLOCK]);

pub struct Sdc {
    dma: Channel,
    wires: Wires,
    card: Option<Card>,
    /// The fastest clock to try; lower after errors
    limit: u32,
    bounce: Bounce,
}

impl Sdc {
    /// The controller, with a DMA channel for it alone. The board has set the pins up (`R_FUNPOS0` bits 24:21).
    pub fn new(_: peripherals::Sdc0, dma: Channel, wires: Wires) -> Sdc {
        dma.allow_longest();
        Sdc {
            dma,
            wires,
            card: None,
            limit: HIGH,
            bounce: Bounce([0; BOUNCE * BLOCK]),
        }
    }

    /// The card that was started last, if it has not failed since.
    pub fn card(&self) -> Option<Card> {
        self.card
    }

    /// Whether the card that was started is still there: asks it, in a fraction of a millisecond.
    pub fn present(&mut self) -> bool {
        let there = self.card.is_some_and(|c| self.status(c.rca).is_ok());
        if !there {
            self.card = None;
        }
        there
    }

    /// Finds the card and makes it ready. Without a card this takes about 2 ms, with one up to a second.
    pub fn start(&mut self) -> Result<Card, Error> {
        self.limit = HIGH;
        self.identify()
    }

    fn identify(&mut self) -> Result<Card, Error> {
        self.card = None;
        self.reset_controller();
        // A transfer of before, reading or writing: the card must end it, or it would go on sending
        let _ = self.ask(12 | R1, 0);
        let _ = self.ready(READY);
        let mut found = Err(Error::NoCard);
        for _ in 0..2 {
            found = self.wake();
            if found.is_ok() {
                break;
            }
        }
        let high_capacity = found?;

        self.command(2 | R2, 0)?;
        let mut cid = [0; 4];
        for word in &mut cid {
            *word = self.response()?;
        }
        let rca = self.ask(3 | R6, 0)? & 0xFFFF_0000;
        self.command(9 | R2, rca)?;
        let mut csd = [0; 4];
        for word in &mut csd {
            *word = self.response()?;
        }
        let blocks = blocks_of(&csd).ok_or(Error::Unusable)?;
        self.ask(7 | R1B, rca)?;
        self.ready(READY)?;
        if !high_capacity {
            self.ask(16 | R1, BLOCK as u32)?;
        }
        if self.wires == Wires::Four {
            self.app(rca, 6 | R1, 2)?;
            R_SDC_CTRL.set(FOUR_WIRES);
        }
        let fast = self.limit > NORMAL && self.high_speed(rca).unwrap_or(false);
        let clock = self.set_clock(if fast { HIGH } else { self.limit.min(NORMAL) });
        let mut id = [0; 15];
        for (i, b) in id.iter_mut().enumerate() {
            *b = cid[i / 4].to_be_bytes()[i % 4];
        }
        let card = Card {
            blocks,
            high_capacity,
            clock,
            id,
            rca,
        };
        // The first command at full speed
        self.status(rca)?;
        self.card = Some(card);
        Ok(card)
    }

    /// From any state to the end of the initialisation. Whether the card counts in blocks.
    fn wake(&mut self) -> Result<bool, Error> {
        let mut second = self.knows_command_8()?;
        if !second {
            // An old card, or one that came into the slot only now and must be asked again
            self.app(0, 41 | R3, 0).map_err(|_| Error::NoCard)?;
            second = self.knows_command_8()?;
        }
        // 3.3 V, and that we know SDHC if the card knew CMD8
        let wish = if second { 0x4020_0000 } else { 0x0020_0000 };
        let start = Instant::now();
        loop {
            match self.app(0, 41 | R3, wish) {
                Ok(ocr) if ocr & 1 << 31 != 0 => return Ok(second && ocr & 1 << 30 != 0),
                Ok(_) => {}
                // Something that answers CMD8 is there, and one that does not may be an MMC, which we do not know
                Err(_) if second => return Err(Error::Unusable),
                Err(_) => return Err(Error::NoCard),
            }
            if start.elapsed() > START {
                return Err(Error::Unusable);
            }
            sleep(Micros(1000));
        }
    }

    /// Puts the card in its first state, and asks for what only cards of version 2 answer.
    fn knows_command_8(&mut self) -> Result<bool, Error> {
        // CMD0 twice, with clocks around: as the stock firmware
        for _ in 0..2 {
            self.clocks()?;
            self.command(0, 0)?;
        }
        self.clocks()?;
        const PATTERN: u32 = 0x1AA;
        match self.ask(8 | R1, PATTERN) {
            Ok(echo) if echo & 0xFFF == PATTERN => Ok(true),
            Ok(_) => Err(Error::Unusable),
            Err(_) => Ok(false),
        }
    }

    /// Asks a card of version 1.10 or later for its fast mode; whether it is in it now.
    fn high_speed(&mut self, rca: u32) -> Result<bool, Error> {
        let mut scr = [0; 2];
        self.command(55 | R1, rca)?;
        self.response()?;
        self.register(51 | R1, 0, &mut scr)?;
        if scr[0] & 0xF == 0 {
            return Ok(false);
        }
        // First group of functions; bytes 12 and 13 say which there are, byte 16 which one is on
        let mut can = [0; 16];
        self.register(6 | R1, 0x00FF_FF01, &mut can)?;
        if can[3] >> 8 & 2 == 0 {
            return Ok(false);
        }
        self.register(6 | R1, 0x80FF_FF01, &mut can)?;
        Ok(can[4] & 0xF == 1)
    }

    /// Reads a register that comes over the data wires, by hand: the first byte is in the lowest bits.
    fn register(&mut self, command: u32, arg: u32, to: &mut [u32]) -> Result<(), Error> {
        self.block_length(4 * to.len())?;
        let r = self.words(command, arg, to);
        self.block_length(BLOCK)?;
        r
    }
    fn words(&mut self, command: u32, arg: u32, to: &mut [u32]) -> Result<(), Error> {
        self.flush();
        self.command(command | DATA, arg)?;
        for word in to {
            wait_until(Micros::from_millis(200), || R_SDC_STATUS.any(DATA_WAITING | ERRORS))?;
            if !R_SDC_STATUS.any(DATA_WAITING) {
                return Err(Error::Damaged);
            }
            *word = R_SDC_DATA_RX.read();
        }
        if R_SDC_STATUS.any(BAD_DATA) {
            return Err(Error::Damaged);
        }
        Ok(())
    }

    /// Reads `to.len() / 512` blocks from number `block` on. Fastest when `to` is aligned to 4 bytes.
    pub fn read(&mut self, block: u32, to: &mut [u8]) -> Result<(), Error> {
        self.check(block, to.len())?;
        let mut block = block;
        if to.as_ptr() as usize & 3 == 0 {
            for part in to.chunks_mut(MOST * BLOCK) {
                self.persist(|s| s.read_blocks(block, part.as_mut_ptr(), part.len() / BLOCK))?;
                block += (part.len() / BLOCK) as u32;
            }
        } else {
            for part in to.chunks_mut(BOUNCE * BLOCK) {
                self.persist(|s| {
                    let to = s.bounce.0.as_mut_ptr();
                    s.read_blocks(block, to, part.len() / BLOCK)
                })?;
                part.copy_from_slice(&self.bounce.0[..part.len()]);
                block += (part.len() / BLOCK) as u32;
            }
        }
        Ok(())
    }

    /// Writes `from.len() / 512` blocks from number `block` on, and returns when the card has them for good.
    pub fn write(&mut self, block: u32, from: &[u8]) -> Result<(), Error> {
        self.check(block, from.len())?;
        let mut block = block;
        if from.as_ptr() as usize & 3 == 0 {
            for part in from.chunks(MOST * BLOCK) {
                self.persist(|s| s.write_blocks(block, part.as_ptr(), part.len() / BLOCK))?;
                block += (part.len() / BLOCK) as u32;
            }
        } else {
            for part in from.chunks(BOUNCE * BLOCK) {
                self.bounce.0[..part.len()].copy_from_slice(part);
                self.persist(|s| s.write_blocks(block, s.bounce.0.as_ptr(), part.len() / BLOCK))?;
                block += (part.len() / BLOCK) as u32;
            }
        }
        Ok(())
    }

    fn check(&self, block: u32, bytes: usize) -> Result<(), Error> {
        assert!(bytes.is_multiple_of(BLOCK), "whole blocks only");
        let card = self.card.ok_or(Error::NoCard)?;
        let count = (bytes / BLOCK) as u64;
        if block as u64 + count > card.blocks as u64 {
            return Err(Error::OutOfRange);
        }
        Ok(())
    }

    /// Does `work`, again if it fails, the last time after a new start of the same card at a lower clock.
    fn persist(&mut self, mut work: impl FnMut(&mut Sdc) -> Result<(), Error>) -> Result<(), Error> {
        let card = self.card.ok_or(Error::NoCard)?;
        let mut result = work(self);
        for attempt in 1..ATTEMPTS {
            match result {
                Ok(()) | Err(Error::Refused(_)) => break,
                Err(_) => {}
            }
            self.abandon();
            if self.status(card.rca).is_err() || attempt + 1 == ATTEMPTS {
                self.limit = NORMAL;
                match self.identify() {
                    Ok(now) if now.id == card.id => {}
                    // Another card: what we were about to write is not for it
                    _ => {
                        self.card = None;
                        return Err(Error::Gone);
                    }
                }
            }
            result = work(self);
        }
        if result.is_err() {
            self.abandon();
        }
        result
    }

    /// Ends a transfer that went wrong, on both sides.
    fn abandon(&mut self) {
        self.dma.reset();
        let _ = self.stop();
        let _ = self.ask(12 | R1, 0);
        let _ = self.ready(READY);
    }

    fn address(&self, block: u32) -> u32 {
        match self.card {
            Some(c) if !c.high_capacity => block * BLOCK as u32,
            _ => block,
        }
    }

    fn read_blocks(&mut self, block: u32, to: *mut u8, count: usize) -> Result<(), Error> {
        let several = count > 1;
        self.ready(READY)?;
        self.flush();
        let command = if several { 18 | SEVERAL } else { 17 };
        self.command(command | R1 | DATA, self.address(block))?;
        self.over()?;
        // SAFETY: `read` lends the memory until the end of this function, and an error stops the channel
        unsafe { self.dma.receive(to, count * BLOCK / 4, Unit::Word, Request::CARD_READ) };
        self.transferred(count)?;
        cache::invalidate(to, count * BLOCK);
        self.settled()?;
        if several {
            self.stop()?;
            self.ask(12 | R1, 0)?;
            self.ready(READY)?;
        }
        Ok(())
    }

    fn write_blocks(&mut self, block: u32, from: *const u8, count: usize) -> Result<(), Error> {
        let several = count > 1;
        self.ready(READY)?;
        let command = if several { 25 | SEVERAL } else { 24 };
        self.idle()?;
        // No interrupt between the command and its data: what the controller sends until they come is not known
        critical_section::with(|_| {
            self.command(command | R1 | DATA | OUT, self.address(block))?;
            self.over()?;
            // SAFETY: `write` lends the memory until the end of this function, and an error stops the channel
            unsafe { self.dma.send(from, count * BLOCK / 4, Unit::Word, Request::CARD_WRITE) };
            Ok::<(), Error>(())
        })?;
        self.transferred(count)?;
        self.settled()?;
        let mut said = 0;
        if several {
            self.stop()?;
            said = self.ask(12 | R1, 0)?;
        }
        self.ready(READY)?;
        said |= self.finished()?;
        match said & REFUSALS {
            0 => Ok(()),
            bits => Err(Error::Refused(bits)),
        }
    }

    /// Waits for the DMA: at worst a card that rests half a second, then 100 KB/s.
    fn transferred(&mut self, count: usize) -> Result<(), Error> {
        self.dma.wait(Micros(1_000_000 + 5_000 * count as u64))?;
        let failed = self.dma.failed();
        // Off again, as the stock firmware leaves it: the count of the next transfer must not start this one's
        self.dma.reset();
        if failed {
            Err(Error::TimedOut)
        } else {
            Ok(())
        }
    }
    /// Waits until the last data and their check code are over, and looks whether it was right. The controller says only
    /// that it has room for more: the last two words, the check code and the card's answer to it (89 clocks) may
    /// still be on their way.
    fn settled(&self) -> Result<(), Error> {
        R_SDC_STATUS.wait_set(ROOM, Micros::from_millis(1000))?;
        let cycles = 128 * 2 * ((R_SDC_CTRL.read() & 0xFF) as u64 + 1);
        sleep(Micros(cycles.div_ceil(clock::cpu_hz() as u64 / 1_000_000) + 1));
        if R_SDC_STATUS.any(BAD_DATA) {
            return Err(Error::Damaged);
        }
        Ok(())
    }

    fn reset_controller(&mut self) {
        self.dma.reset();
        R_SDC_STATUS.write(ALL);
        if R_SDC_STATUS.any(BUSY) && R_SDC_CTRL.any(ON) {
            let _ = self.stop();
        }
        R_SDC_INTEN.write(0);
        R_SDC_CTRL.write((BLOCK as u32) << 16 | DMA | divisor(clock::cpu_hz(), SLOW));
        R_SDC_ARGUMENT.write(0);
        R_SDC_CMMAND.write(0);
        R_SDC_STATUS.write(ALL);
        // Role unknown; values and order from the stock firmware
        SDC_24.write(3);
        SDC_28.write(100_000 / (0x1_0000 / (clock::cpu_hz() / 1_000_000)));
        R_SDC_CTRL.set(ON);
    }

    /// Sets the card's clock to `hz` or the next lower one; that.
    fn set_clock(&self, hz: u32) -> u32 {
        let cpu = clock::cpu_hz();
        let d = divisor(cpu, hz);
        let _ = self.idle();
        R_SDC_CTRL.modify(|v| v & !0xFF | d);
        cpu / (2 * (d + 1))
    }
    fn block_length(&self, bytes: usize) -> Result<(), Error> {
        self.idle()?;
        R_SDC_CTRL.modify(|v| v & 0xF000_FFFF | (bytes as u32) << 16);
        Ok(())
    }

    /// Until the controller is free. It may still wait for a card that is busy with what it got.
    fn idle(&self) -> Result<(), Error> {
        Ok(R_SDC_STATUS.wait_clear(BUSY, READY)?)
    }
    /// Forgets data that nobody took.
    fn flush(&self) {
        R_SDC_DATA_RX.read();
        if R_SDC_STATUS.any(DATA_WAITING) {
            R_SDC_DATA_RX.read();
        }
    }
    /// Lets the controller end a transfer of several blocks.
    fn stop(&self) -> Result<(), Error> {
        R_SDC_CMMAND.write(STOP);
        Ok(R_SDC_CMMAND.wait_clear(STOP, Micros::from_millis(1000))?)
    }
    /// The 74 clocks or more that a card needs at first, and to show that it is no longer busy.
    fn clocks(&self) -> Result<(), Error> {
        self.idle()?;
        R_SDC_STATUS.write(ALL);
        R_SDC_CMMAND.write(CLOCKS);
        // Bit 2 comes with a card in the slot; without one that is not known
        if R_SDC_STATUS.wait_set(COMMAND_OVER | ERRORS, SHORT).is_err() {
            self.idle()?;
        }
        fault(R_SDC_STATUS.read())
    }
    /// Waits until the card is not busy.
    fn ready(&self, limit: Micros) -> Result<(), Error> {
        let start = Instant::now();
        loop {
            self.clocks()?;
            if !R_SDC_STATUS.any(CARD_BUSY) {
                return Ok(());
            }
            if start.elapsed() > limit {
                return Err(Error::TimedOut);
            }
        }
    }

    fn command(&self, command: u32, arg: u32) -> Result<(), Error> {
        self.idle()?;
        R_SDC_STATUS.write(ALL);
        R_SDC_ARGUMENT.write(arg);
        R_SDC_CMMAND.write(command | GO);
        Ok(())
    }
    /// Waits for the end of a command whose answer is not read. That the controller is not busy does not tell it: it may
    /// not have begun.
    fn over(&self) -> Result<(), Error> {
        R_SDC_STATUS.wait_set(COMMAND_OVER | ERRORS, SHORT)?;
        fault(R_SDC_STATUS.read())
    }
    /// 32 bits of the answer to a command.
    fn response(&self) -> Result<u32, Error> {
        R_SDC_STATUS.wait_set(RESPONSE | ERRORS, SHORT)?;
        fault(R_SDC_STATUS.read())?;
        Ok(R_SDC_RESPONSE.read())
    }
    fn ask(&self, command: u32, arg: u32) -> Result<u32, Error> {
        self.command(command, arg)?;
        self.response()
    }
    fn app(&self, rca: u32, command: u32, arg: u32) -> Result<u32, Error> {
        if self.ask(55 | R1, rca)? & APP == 0 {
            return Err(Error::Unusable);
        }
        self.ask(command, arg)
    }
    /// Waits until the card itself says that it has written everything; its status, with the errors of the write.
    fn finished(&self) -> Result<u32, Error> {
        let (rca, start, mut said) = (self.card.map_or(0, |c| c.rca), Instant::now(), 0);
        loop {
            let now = self.status(rca)?;
            said |= now & REFUSALS;
            if now & (STATE | READY_FOR_DATA) == TRANSFER | READY_FOR_DATA {
                return Ok(said);
            }
            if start.elapsed() > READY {
                return Err(Error::TimedOut);
            }
        }
    }
    /// CMD13: the card's status.
    fn status(&self, rca: u32) -> Result<u32, Error> {
        self.ask(13 | R1, rca)
    }
}

fn fault(status: u32) -> Result<(), Error> {
    if status & NO_ANSWER != 0 {
        Err(Error::Gone)
    } else if status & ERRORS != 0 {
        Err(Error::Damaged)
    } else {
        Ok(())
    }
}

/// Bits 7:0 of `R_SDC_CTRL` for a clock of `hz` at most: the CPU's / (2 x (divisor + 1)).
const fn divisor(cpu: u32, hz: u32) -> u32 {
    let d = cpu.div_ceil(2 * hz);
    if d == 0 {
        0
    } else if d > 256 {
        255
    } else {
        d - 1
    }
}

/// The size in the card's CSD, high word first; `None` for a structure we do not know.
fn blocks_of(csd: &[u32; 4]) -> Option<u32> {
    // Bits 127 (in the first word) to 0
    let field = |high: u32, low: u32| {
        let all = (csd[0] as u128) << 96 | (csd[1] as u128) << 64 | (csd[2] as u128) << 32 | csd[3] as u128;
        (all >> low) as u32 & (u32::MAX >> (31 - (high - low)))
    };
    match field(127, 126) {
        0 => {
            let shift = field(49, 47) + 2 + field(83, 80);
            (field(73, 62) + 1).checked_shl(shift.checked_sub(9)?)
        }
        1 => (field(69, 48) + 1).checked_mul(1024),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clocks_of_the_stock_firmware() {
        assert_eq!(divisor(144_000_000, SLOW), 0xB3);
        assert_eq!(divisor(144_000_000, NORMAL), 2);
        assert_eq!(divisor(144_000_000, HIGH), 1);
        assert_eq!(divisor(22_500_000, HIGH), 0);
    }
    /// The CSD with these fields (high bit, low bit, value).
    fn csd(fields: &[(u32, u32)]) -> [u32; 4] {
        let all = fields.iter().fold(0u128, |v, (low, x)| v | (*x as u128) << low);
        [(all >> 96) as u32, (all >> 64) as u32, (all >> 32) as u32, all as u32]
    }
    #[test]
    fn sizes() {
        // 32 GB card: C_SIZE counts 512 KiB. The number of blocks is that of the camera's own card.
        let card = csd(&[(126, 1), (48, 61_071_360 / 1024 - 1)]);
        assert_eq!(blocks_of(&card), Some(61_071_360));
        // 2 GB: blocks of 1024 bytes, 4096 x 512 of them
        let card = csd(&[(80, 10), (62, 4095), (47, 7)]);
        assert_eq!(blocks_of(&card), Some(4_194_304));
        // 1 GB: blocks of 512 bytes, 3840 x 512 of them
        let card = csd(&[(80, 9), (62, 3839), (47, 7)]);
        assert_eq!(blocks_of(&card), Some(1_966_080));
        assert_eq!(blocks_of(&csd(&[(126, 3)])), None);
    }
}
