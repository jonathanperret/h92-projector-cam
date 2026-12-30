//! 0xC0260000: the SD card controller, and the card behind it. Read in the stock firmware: driver at 0x10FA4 to
//! 0x11870,
//! card start-up at 0xC5C8, reads and writes at 0xD27C and 0xD354.
//!
//! +0x00 data to the card, +0x04 data from the card (32 bits; also the DMA addresses, request 0x18)
//! +0x08 command: bits 5-0 number, 7 go, 8 with data, 9 the data goes out, 10 several blocks, 14-12 response kind
//!    (0 none, 2 the 136-bit one); 0x40 alone ends a transfer, 0x800 alone sends clocks
//! +0x0C argument, +0x10 response, 32 bits at a time, high word first
//! +0x14 status (write 1 to clear): bit 0 controller busy, 1 card busy, 2 command over, 6 response waiting, 7 data
//!    waiting, 8 transfer over, 10 transfer failed; 4, 5 and 9 are errors (mask 0x230), 9 when no answer comes
//! +0x18 control: bits 7-0 clock divisor, 8 four data wires, 11 clock on, 27-16 block length
//! +0x1C interrupt enable: the stock firmware never sets it
//!
//! Not modelled: the pins, how many data wires are used (the stock firmware uses one, read, 0xC690), and that bit 1
//! needs clocks to change.
//!
//! Commands and transfers take no time, but for a command that nothing answers, see `UNANSWERED`, and the card's own
//! start after its reset, if a test asks for it: `Sdc::wake_up`. The end of a written block takes time only if a test asks
//! for it, too: `Sdc::block_end` and `Sdc::programming`. The card is an SDHC
//! card: its answers follow the SD specification, for the commands that this firmware sends.
use crate::log::Model;
use std::collections::VecDeque;

const BUSY: u32 = 1;
const CARD_BUSY: u32 = 1 << 1;
const COMMAND_OVER: u32 = 1 << 2;
/// The timeout bit of the SDK of related chips. The stock firmware treats the three error bits alike.
const NO_ANSWER: u32 = 1 << 9;
const RESPONSE: u32 = 1 << 6;
const DATA: u32 = 1 << 7;
const TRANSFER_OVER: u32 = 1 << 8;

/// Card clocks until a command without an answer is over: the command's 48 bits, then the 64 clocks that the SD
/// specification gives a card to begin its answer
const UNANSWERED: u64 = 48 + 64;

pub const BLOCK: usize = 512;
/// The largest card made up from an image that is cut short
const MAX_CUT: usize = 1 << 31;
/// The relative address that the card gives itself
const RCA: u32 = 0x1234;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Idle = 0,
    Ident = 2,
    Standby = 3,
    Transfer = 4,
}

pub struct Card {
    /// The start of the card, as far as anything was written; zeros follow. A copy: the file on disk is not
    /// written.
    pub data: Vec<u8>,
    /// Its capacity in bytes, a multiple of 512 KiB
    pub size: usize,
    state: State,
    /// The last command was CMD55: the next one is of the other set
    app: bool,
}

impl Card {
    /// The capacity is that of the image, or what its first partition needs if the image ends before that.
    pub fn new(data: Vec<u8>) -> Self {
        let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        let partition = match data.get(510..512) {
            Some([0x55, 0xaa]) if data[450] != 0 => {
                word(454).saturating_add(word(458)).saturating_mul(BLOCK)
            }
            _ => 0,
        };
        let size = data.len().max(partition.min(MAX_CUT));
        Card {
            size: size.max(1).next_multiple_of(0x8_0000),
            data,
            state: State::Idle,
            app: false,
        }
    }
    fn status(&self) -> u32 {
        (self.state as u32) << 9 | 1 << 8 | (self.app as u32) << 5
    }
    /// 16 bytes, first byte sent first
    fn csd(&self) -> [u8; 16] {
        let size = (self.size / 0x8_0000 - 1) as u32;
        let mut d = [
            0x40, 0x0e, 0, 0x32, 0x5b, 0x59, 0, 0, 0, 0, 0x7f, 0x80, 0x0a, 0x40, 0, 1,
        ];
        d[7..10].copy_from_slice(&size.to_be_bytes()[1..]);
        d
    }
}

#[derive(Default)]
enum Transfer {
    #[default]
    None,
    /// A register of the card
    Register(VecDeque<u8>),
    Read(usize),
    Write(usize),
}

#[derive(Default)]
pub struct Sdc {
    pub card: Option<Card>,
    arg: u32,
    ctrl: u32,
    inten: u32,
    command: u32,
    status: u32,
    response: VecDeque<u32>,
    transfer: Transfer,
    /// CPU clock cycles until the command that has no answer is over
    wait: u64,
    /// The stock firmware read the status during that time
    polled: bool,
    /// CPU clock cycles after CMD0 during which the card answers ACMD41 with "not ready yet". The SD specification allows a
    /// second; 0 here, unless a test sets it.
    pub wake_up: u64,
    waking: u64,
    /// Card clocks that the end of a written block takes after its last word is in the controller: the word itself, the
    /// check code, the card's answer to it. A command, a stop or clocks before that lose the block. What the
    /// camera's controller does then is not known; 0 here, unless a test sets it.
    pub block_end: u64,
    /// CPU clock cycles until that is over, where the block is, and what was there before
    ending: u64,
    last: (usize, Vec<u8>),
    /// CPU clock cycles that the card is busy after the end of a write; 0 here, unless a test sets it.
    pub programming: u64,
    busy: u64,
    /// Blocks lost, and commands with data sent to a busy card
    pub spoilt: u32,
    /// Commands that the card does not know: (number, after CMD55)
    pub unknown: Vec<(u32, bool)>,
    pub bytes_read: u64,
    pub bytes_written: u64,
}

impl Sdc {
    pub fn advance(&mut self, cycles: u64) {
        self.waking = self.waking.saturating_sub(cycles);
        self.busy = self.busy.saturating_sub(cycles.saturating_sub(self.ending));
        self.ending = self.ending.saturating_sub(cycles);
        if self.wait > 0 {
            self.wait = self.wait.saturating_sub(cycles);
            if self.wait == 0 {
                self.polled = false;
                self.status |= COMMAND_OVER | NO_ANSWER;
            }
        }
    }
    /// The stock firmware polls the status for the end of a command.
    pub fn awaited(&self) -> bool {
        self.polled && self.wait > 0
    }
    /// Something else runs now, until the next poll.
    pub fn interrupted(&mut self) {
        self.polled = false;
    }
    /// The card's clock is the CPU's divided by this (read, 0x11268)
    fn divisor(&self) -> u64 {
        2 * (self.ctrl as u64 & 0xff) + 2
    }

    /// Something is sent to the card: the block that is still on its way is lost.
    fn cut(&mut self) {
        let early = std::mem::take(&mut self.ending) > 0;
        if let (true, Some(card)) = (early, &mut self.card) {
            let (at, before) = &self.last;
            card.data[*at..at + BLOCK].copy_from_slice(before);
            self.spoilt += 1;
        }
    }

    pub fn read(&mut self, o: u32) -> Option<(u32, Model)> {
        let v = match o {
            4 => u32::from_le_bytes(self.take(4).try_into().unwrap()),
            8 => self.command,
            0xc => self.arg,
            0x10 => self.response.pop_front().unwrap_or(0),
            0x14 => {
                let mut s = self.status | TRANSFER_OVER;
                if self.wait > 0 {
                    self.polled = true;
                    s |= BUSY;
                }
                if !self.response.is_empty() {
                    s |= RESPONSE;
                }
                if self.has_data() {
                    s |= DATA;
                }
                if self.busy > 0 {
                    s |= CARD_BUSY;
                }
                s
            }
            0x18 => self.ctrl,
            0x1c => self.inten,
            _ => return None,
        };
        Some((v, Model::Modelled))
    }

    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0 => self.give(&v.to_le_bytes()),
            8 => {
                self.cut();
                self.command = v & !0xc0; // "go" and "end" fall at once
                if v & 0x40 != 0 {
                    self.transfer = Transfer::None;
                } else if v & 0x80 != 0 {
                    self.run(v);
                } else {
                    self.status |= COMMAND_OVER;
                }
            }
            0xc => self.arg = v,
            0x14 => self.status &= !v,
            0x18 => self.ctrl = v,
            0x1c => self.inten = v,
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }

    fn has_data(&self) -> bool {
        match &self.transfer {
            Transfer::Register(d) => !d.is_empty(),
            Transfer::Read(_) => true,
            _ => false,
        }
    }

    /// Bytes from the card, for the data register and the DMA.
    pub fn take(&mut self, n: usize) -> Vec<u8> {
        let mut out = vec![0; n];
        match (&mut self.transfer, &self.card) {
            (Transfer::Register(d), _) => {
                for b in &mut out {
                    *b = d.pop_front().unwrap_or(0);
                }
            }
            (Transfer::Read(at), Some(card)) => {
                if let Some(rest) = card.data.get(*at..) {
                    let k = n.min(rest.len());
                    out[..k].copy_from_slice(&rest[..k]);
                }
                *at += n;
                self.bytes_read += n as u64;
            }
            _ => {}
        }
        out
    }

    /// Bytes to the card.
    pub fn give(&mut self, d: &[u8]) {
        let block_end = self.block_end * self.divisor();
        if let (Transfer::Write(at), Some(card)) = (&mut self.transfer, &mut self.card) {
            let end = *at + d.len();
            if block_end > 0 && end <= card.size {
                let first = (end - 1) / BLOCK * BLOCK;
                if *at <= first {
                    let there = card.data.get(first..).unwrap_or_default();
                    let mut before = there[..there.len().min(BLOCK)].to_vec();
                    before.resize(BLOCK, 0);
                    self.last = (first, before);
                }
                if end.is_multiple_of(BLOCK) {
                    self.ending = block_end;
                }
            }
            self.busy = self.programming;
            if end <= card.size {
                if card.data.len() < end {
                    card.data.resize(end, 0);
                }
                card.data[*at..end].copy_from_slice(d);
            }
            *at += d.len();
            self.bytes_written += d.len() as u64;
        }
    }

    fn run(&mut self, v: u32) {
        self.response.clear();
        self.transfer = Transfer::None;
        self.wait = 0;
        let (n, kind) = (v & 0x3f, v >> 12 & 7);
        match self.answer(n) {
            None if kind != 0 => {
                self.wait = UNANSWERED * self.divisor();
                return;
            }
            Some(words) if kind != 0 => self.response.extend(words),
            _ => {}
        }
        self.status |= COMMAND_OVER;
    }

    /// What the card answers to command `n`, high word first; `None` if it stays silent.
    fn answer(&mut self, n: u32) -> Option<Vec<u32>> {
        let arg = self.arg;
        let card = self.card.as_mut()?;
        let app = std::mem::take(&mut card.app);
        let programming = self.busy > 0;
        if programming && !matches!(n, 0 | 12 | 13) {
            self.spoilt += 1;
        }
        // State 7, not ready for data
        let status = if programming { 7 << 9 } else { card.status() };
        let words = |d: [u8; 16]| -> Vec<u32> {
            d.chunks(4)
                .map(|c| u32::from_be_bytes(c.try_into().unwrap()))
                .collect()
        };
        let block = arg as usize * BLOCK;
        match (app, n) {
            (_, 0) => {
                card.state = State::Idle;
                self.waking = self.wake_up;
            }
            (_, 55) => {
                card.app = true;
                return Some(vec![card.status()]);
            }
            // SD status: 64 bytes, all "not defined"
            (true, 13) => self.transfer = Transfer::Register(vec![0; 64].into()),
            (true, 41) if self.waking > 0 => return Some(vec![0x00ff_8000]),
            // Ready, block addresses, 2.7 to 3.6 V
            (true, 41) => return Some(vec![0xc0ff_8000]),
            // SCR: version 2, one and four data wires
            (true, 51) => {
                self.transfer = Transfer::Register(vec![0x02, 0x35, 0x80, 0, 0, 0, 0, 0].into())
            }
            (true, 6 | 42) => {}
            (false, 2) => {
                card.state = State::Ident;
                return Some(words(*b"\x00EMU12345\x10\x00\x00\x00\x01\xac\x01"));
            }
            (false, 3) => {
                card.state = State::Standby;
                return Some(vec![RCA << 16 | status & 0x1fff]);
            }
            // The functions that the card can switch to: normal and high speed
            (false, 6) => {
                let mut d = vec![0; 64];
                d[1] = 100; // mA
                d[13] = 3;
                d[16] = arg as u8 & 1;
                self.transfer = Transfer::Register(d.into());
            }
            (false, 7) => {
                card.state = if arg >> 16 == RCA {
                    State::Transfer
                } else {
                    State::Standby
                }
            }
            (false, 8) => return Some(vec![arg & 0xfff]),
            (false, 9) => return Some(words(card.csd())),
            (false, 12 | 13 | 16) => {}
            (false, 17 | 18) => self.transfer = Transfer::Read(block),
            (false, 24 | 25) => self.transfer = Transfer::Write(block),
            _ => {
                if !self.unknown.contains(&(n, app)) {
                    self.unknown.push((n, app));
                }
                return None;
            }
        }
        Some(vec![status])
    }
}
