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
//! start after its reset, if a test asks for it: `Sdc::wake_up`; and the command of a write, see `WRITE_COMMAND`. The card is
//! an SDHC
//! card: its answers follow the SD specification, for the commands that this firmware sends.
use crate::log::Model;
use std::collections::VecDeque;

const BUSY: u32 = 1;
const COMMAND_OVER: u32 = 1 << 2;
/// The timeout bit of the SDK of related chips. The stock firmware treats the three error bits alike.
const NO_ANSWER: u32 = 1 << 9;
const RESPONSE: u32 = 1 << 6;
const DATA: u32 = 1 << 7;
const TRANSFER_OVER: u32 = 1 << 8;

/// Card clocks until a command without an answer is over: the command's 48 bits, then the 64 clocks that the SD
/// specification gives a card to begin its answer
const UNANSWERED: u64 = 48 + 64;
/// Card clocks from the command of a write until bit 2 of the status, "command over", comes. GUESS, both the time and
/// that bit 0 reads 0 all along: the SD specification allows 160 clocks, but a driver of ours that went on when it saw
/// either that 0 or bit 2 always wrote wrong blocks on the camera after a read, see `Sdc::give`, and here it needs up
/// to 1000 CPU cycles until its DMA starts. The stock firmware takes some 2400 (run).
const WRITE_COMMAND: u64 = 300;
/// Bytes that the DMA moves at once, and that are lost but for the last word when it starts too early
const BURST: usize = 32;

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

/// Where a card's contents are, if not in the emulator's memory: whole blocks, inside the card's capacity.
pub trait Storage: Send {
    fn read(&mut self, at: usize, to: &mut [u8]);
    fn write(&mut self, at: usize, from: &[u8]);
}

/// A card's `Storage`, and the block that is being moved in smaller pieces
struct Stored {
    storage: Box<dyn Storage>,
    /// The last block read in pieces, and its place
    read: Option<(usize, [u8; BLOCK])>,
    /// The start of a block to be written. Like a card, it writes nothing of a block that does not come whole.
    begun: Vec<u8>,
}

impl Stored {
    fn read(&mut self, mut at: usize, mut to: &mut [u8]) {
        while !to.is_empty() {
            let (inside, whole) = (at % BLOCK, to.len() / BLOCK * BLOCK);
            let n = if inside == 0 && whole > 0 {
                self.storage.read(at, &mut to[..whole]);
                whole
            } else {
                let start = at - inside;
                if self.read.is_none_or(|(s, _)| s != start) {
                    let mut block = [0; BLOCK];
                    self.storage.read(start, &mut block);
                    self.read = Some((start, block));
                }
                let n = to.len().min(BLOCK - inside);
                if let Some((_, block)) = &self.read {
                    to[..n].copy_from_slice(&block[inside..inside + n]);
                }
                n
            };
            at += n;
            to = &mut to[n..];
        }
    }
    /// The bytes of a transfer come in order.
    fn write(&mut self, at: usize, d: &[u8]) {
        let start = at - self.begun.len();
        self.begun.extend(d);
        let whole = self.begun.len() / BLOCK * BLOCK;
        if whole > 0 {
            self.storage.write(start, &self.begun[..whole]);
            self.begun.drain(..whole);
            self.read = None;
        }
    }
}

pub struct Card {
    /// The start of the card, as far as anything was written; zeros follow. A copy: the file on disk is not
    /// written. Empty if the card has a `Storage`.
    pub data: Vec<u8>,
    stored: Option<Stored>,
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
            stored: None,
            state: State::Idle,
            app: false,
        }
    }
    /// A card of `size` bytes whose contents are elsewhere: all that is written goes there at once.
    pub fn with_storage(storage: Box<dyn Storage>, size: usize) -> Self {
        Card {
            data: vec![],
            stored: Some(Stored {
                storage,
                read: None,
                begun: vec![],
            }),
            // Not more than there is
            size: size / 0x8_0000 * 0x8_0000,
            state: State::Idle,
            app: false,
        }
    }
    /// The same card after its supply was off
    pub fn restarted(self) -> Self {
        match self.stored {
            Some(s) => Card::with_storage(s.storage, self.size),
            None => Card::new(self.data),
        }
    }
    fn read(&mut self, at: usize, out: &mut [u8]) {
        let Some(stored) = &mut self.stored else {
            if let Some(rest) = self.data.get(at..) {
                let k = out.len().min(rest.len());
                out[..k].copy_from_slice(&rest[..k]);
            }
            return;
        };
        let k = out.len().min(self.size.saturating_sub(at));
        stored.read(at, &mut out[..k]);
    }
    fn write(&mut self, at: usize, d: &[u8]) {
        let end = at + d.len();
        if end > self.size {
            return;
        }
        if let Some(stored) = &mut self.stored {
            return stored.write(at, d);
        }
        if self.data.len() < end {
            self.data.resize(end, 0);
        }
        self.data[at..end].copy_from_slice(d);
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
    /// The same until the command of a write is over
    asking: u64,
    /// The last blocks moved were read
    has_read: bool,
    /// This write comes right after a read
    turned: bool,
    /// The stock firmware read the status during that time
    polled: bool,
    /// CPU clock cycles after CMD0 during which the card answers ACMD41 with "not ready yet". The SD specification allows a
    /// second; 0 here, unless a test sets it.
    pub wake_up: u64,
    waking: u64,
    /// Commands that the card does not know: (number, after CMD55)
    pub unknown: Vec<(u32, bool)>,
    pub bytes_read: u64,
    pub bytes_written: u64,
}

impl Sdc {
    pub fn advance(&mut self, cycles: u64) {
        self.waking = self.waking.saturating_sub(cycles);
        if self.asking > 0 {
            self.asking = self.asking.saturating_sub(cycles);
            if self.asking == 0 {
                self.status |= COMMAND_OVER;
            }
        }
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
        match (&mut self.transfer, &mut self.card) {
            (Transfer::Register(d), _) => {
                for b in &mut out {
                    *b = d.pop_front().unwrap_or(0);
                }
            }
            (Transfer::Read(at), Some(card)) => {
                card.read(*at, &mut out);
                *at += n;
                self.bytes_read += n as u64;
            }
            _ => {}
        }
        out
    }

    /// Bytes to the card, all that a DMA moves at once. If it starts before the command is over, and the card was read
    /// before, the card gets 8 zero words, then the data from the eighth word on: all of the transfer is one word late,
    /// the last word is missing, and there is no error. After another write nothing is wrong (all seen on the camera;
    /// that the early start is the cause is inferred).
    pub fn give(&mut self, d: &[u8]) {
        if self.turned && self.asking > 0 && d.len() > BURST {
            self.turned = false;
            let mut late = vec![0; BURST];
            late.extend(&d[BURST - 4..d.len() - 4]);
            return self.give(&late);
        }
        if let (Transfer::Write(at), Some(card)) = (&mut self.transfer, &mut self.card) {
            card.write(*at, d);
            *at += d.len();
            self.bytes_written += d.len() as u64;
        }
    }

    fn run(&mut self, v: u32) {
        self.response.clear();
        self.transfer = Transfer::None;
        (self.wait, self.asking) = (0, 0);
        let (n, kind) = (v & 0x3f, v >> 12 & 7);
        match self.answer(n) {
            None if kind != 0 => {
                self.wait = UNANSWERED * self.divisor();
                return;
            }
            Some(words) if kind != 0 => self.response.extend(words),
            _ => {}
        }
        match self.transfer {
            Transfer::Read(_) => self.has_read = true,
            Transfer::Write(_) => {
                self.turned = std::mem::take(&mut self.has_read);
                self.asking = WRITE_COMMAND * self.divisor();
                return;
            }
            _ => {}
        }
        self.status |= COMMAND_OVER;
    }

    /// What the card answers to command `n`, high word first; `None` if it stays silent.
    fn answer(&mut self, n: u32) -> Option<Vec<u32>> {
        let arg = self.arg;
        let card = self.card.as_mut()?;
        let app = std::mem::take(&mut card.app);
        let status = card.status();
        let words = |d: [u8; 16]| -> Vec<u32> {
            d.chunks(4)
                .map(|c| u32::from_be_bytes(c.try_into().unwrap()))
                .collect()
        };
        let block = arg as usize * BLOCK;
        if let Some(stored) = &mut card.stored {
            (stored.read, stored.begun) = (None, vec![]);
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    struct Shared(Arc<Mutex<Vec<u8>>>);
    impl Storage for Shared {
        fn read(&mut self, at: usize, to: &mut [u8]) {
            assert!(at.is_multiple_of(BLOCK) && to.len().is_multiple_of(BLOCK));
            to.copy_from_slice(&self.0.lock().unwrap()[at..][..to.len()]);
        }
        fn write(&mut self, at: usize, from: &[u8]) {
            assert!(at.is_multiple_of(BLOCK) && from.len().is_multiple_of(BLOCK));
            self.0.lock().unwrap()[at..][..from.len()].copy_from_slice(from);
        }
    }

    /// Sends command `n`, with an answer.
    fn send(s: &mut Sdc, n: u32, arg: u32) {
        s.write(0xc, arg);
        s.write(8, 1 << 12 | 0x80 | n);
    }

    /// Two blocks are written after a read or a write, with the DMA so many card clocks after the command.
    fn written(before: u32, clocks: u64) -> (Vec<u32>, Vec<u32>) {
        let mut s = Sdc {
            card: Some(Card::new(vec![0xff; 0x8_0000])),
            ..Default::default()
        };
        send(&mut s, before, 9);
        s.advance(10_000);
        s.write(0x14, 0xffff);
        send(&mut s, 25, 3);
        s.advance(clocks * s.divisor());
        let over = s.read(0x14).unwrap().0 & COMMAND_OVER != 0;
        assert_eq!(over, clocks >= WRITE_COMMAND);
        let words: Vec<u32> = (1..=256).collect();
        let d: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        s.give(&d);
        let on_card = &s.card.unwrap().data[3 * BLOCK..5 * BLOCK];
        let got = on_card
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b));
        (words, got.collect())
    }
    #[test]
    fn early_data_after_a_read() {
        for (before, clocks) in [(17, WRITE_COMMAND), (24, 0), (25, WRITE_COMMAND - 1)] {
            let (sent, got) = written(before, clocks);
            assert!(sent == got, "{before} {clocks}");
        }
        for before in [17, 18] {
            let (sent, got) = written(before, WRITE_COMMAND - 1);
            assert!(got[..8] == [0; 8] && got[8..] == sent[7..255], "{before}");
        }
    }

    #[test]
    fn storage() {
        const SIZE: usize = 0x8_0000;
        let kept = Arc::new(Mutex::new(vec![0; SIZE]));
        let mut s = Sdc {
            card: Some(Card::with_storage(Box::new(Shared(kept.clone())), SIZE)),
            ..Default::default()
        };
        let d: Vec<u8> = (0..4 * BLOCK).map(|i| (i % 251) as u8).collect();
        send(&mut s, 25, 3);
        // Words, then more than a block, as the DMA does
        for w in d[..BLOCK + 8].chunks(4) {
            s.give(w);
        }
        assert_eq!(kept.lock().unwrap()[3 * BLOCK..][..BLOCK], d[..BLOCK]);
        // Of a block that is not whole, nothing
        assert!(kept.lock().unwrap()[4 * BLOCK..].iter().all(|b| *b == 0));
        s.give(&d[BLOCK + 8..]);
        assert_eq!(kept.lock().unwrap()[3 * BLOCK..][..d.len()], d);

        s.card = s.card.take().map(Card::restarted);
        send(&mut s, 18, 3);
        let mut back = s.take(4);
        back.extend(s.take(2 * BLOCK));
        back.extend(s.take(2 * BLOCK - 4));
        assert!(back == d);
        // A transfer that is cut leaves nothing for the next one
        send(&mut s, 24, 9);
        s.give(&[1; 100]);
        send(&mut s, 24, 10);
        s.give(&[2; BLOCK]);
        assert_eq!(kept.lock().unwrap()[9 * BLOCK..][..BLOCK], [0; BLOCK]);
        assert_eq!(kept.lock().unwrap()[10 * BLOCK..][..BLOCK], [2; BLOCK]);
        // Past the end
        send(&mut s, 25, (SIZE / BLOCK) as u32 - 1);
        s.give(&[3; BLOCK]);
        s.give(&[4; BLOCK]);
        send(&mut s, 18, (SIZE / BLOCK) as u32 - 1);
        let end = s.take(2 * BLOCK);
        assert!(end[..BLOCK] == [3; BLOCK] && end[BLOCK..] == [0; BLOCK]);
    }
}
