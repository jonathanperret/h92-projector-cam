//! 0xD1100000: the USB device controller. Read in the BootROM and the stock firmware, with the names of the maker's
//! kit: ../../../docs/hardware/soc/usb.md. The computer at the other end is `usb_host`.
//!
//! Not modelled: suspend by an idle bus, the times in the video header, and the meaning of the transceiver's registers.
//!
//! The pairs 8, 9 and 10, 11, which the maker's kit has, are not on this chip: their registers read 0, and they pass
//! nothing. The pipe at +0x580, meant to receive sound, can be switched on, and nothing ever comes: as on the camera.
//!
//! GUESSES: what stops at the reset of bit 18 of +0x80 is everything but the transceiver, and the device is then
//! disconnected; `rUDC_STALL_CTRL` reads 0; a set-up packet ends endpoint 0's stall and what it was sending; the
//! program does not see the requests that the controller answers.
//!
//! Endpoint 7 is NOT as on the camera, which sent an empty packet in each frame with the stock firmware's two sequences
//! (seen); what makes it send the data is not known. Here (guess) they work: a packet is all that its queue holds, or as
//! much as the computer takes, whatever the alternate setting.
//!
//! GUESSES for endpoint 5, of which the stock webcam's side is read: the DMA is done when its last bytes are in the queue
//! of 4096; the computer gets 256, 512 or 1024 bytes in a packet, by the setting of interface 1, and 512 at most at full
//! speed; a packet goes when it is full, or ends the frame, and an empty header otherwise. The end is marked by bit 1
//! of +0x148, which stays until the last packet has gone.
use super::usb_host::Host;
use crate::log::Model;
use std::collections::VecDeque;

// rDLCIF_UDLC, +0x400
const RESET: u32 = 1;
const SETUP: u32 = 1 << 2;
const EP0_OUT: u32 = 1 << 3;
const EP0_IN: u32 = 1 << 4;
const DMA_SENT: u32 = 1 << 15;
const SUSPEND: u32 = 1 << 16;
const RESUME: u32 = 1 << 17;
const CONFIGURED: u32 = 1 << 18;
const RESET_END: u32 = 1 << 19;
const HOST_CLEARS_STALL: u32 = 1 << 12;
// rSTANDARD_REQ_IF, +0x410
const CLEARED_EP0: u32 = 1;
const CLEARED_EPX: u32 = 1 << 1;
const SET_ADDRESS: u32 = 1 << 8;
const SET_INTERFACE: u32 = 1 << 9;
// rEP0_CTRL, +0x34C
const DIRECTION_IN: u32 = 1;
const SETUP_THERE: u32 = 6;
const IN_VALID: u32 = 1 << 4;
const OUT_VALID: u32 = 1 << 6;
const EP0_ON: u32 = 1 << 8;
// The DMA registers
const START: u32 = 1 << 31;
const EMPTY_DONE: u32 = 1 << 30;
const TO_MEMORY: u32 = 1 << 28;
const LENGTH: u32 = 0xff_ffff;

const SOFT_RESET: u32 = 1 << 18;
const DISCONNECT: u32 = 1 << 31;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    Full,
    High,
}

/// What the device answers to one packet of the computer
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Data(Vec<u8>),
    Ack,
    /// Not now: the computer tries again
    Nak,
    Stall,
}

/// Memory that the bus must move for the DMA
pub enum Copy {
    /// Length bytes from this address are wanted by endpoint 7
    Sound(u32, usize),
    /// So many bytes from this address go to the computer
    FromMemory(u32, usize),
    ToMemory(u32, Vec<u8>),
}

/// The bulk endpoints 1 and 2, with the queue that they share
#[derive(Default)]
struct Pair {
    ctrl: u32,
    halves: u32,
    lanes: u32,
    dma: u32,
    dma_addr: u32,
    /// What the DMA has fetched and the computer has not taken yet
    fetched: Option<VecDeque<u8>>,
    /// Being written by the code, then complete
    tx: Vec<u8>,
    ready: bool,
    rx: VecDeque<u8>,
    rx_len: u32,
    rx_full: bool,
}

// rEP12_CTRL
const BULK_IN_ON: u32 = 1 << 8;
const BULK_OUT_ON: u32 = 1 << 9;
// rDLCIF_UDLC
const BULK_SENT: u32 = 1 << 6;
const BULK_RECEIVED: u32 = 1 << 7;
/// rUDC_IRQ_FLAG
const DMA_RECEIVED: u32 = 1 << 25;

impl Pair {
    fn write_ctrl(&mut self, v: u32) {
        // Bits 3 and 4 are commands, bits 5 and 6 only read
        self.ctrl = v & !0x7c;
        if v & 1 << 2 != 0 {
            self.empty();
        }
        if v & 1 << 3 != 0 {
            self.rx.clear();
            self.rx_full = false;
        }
        if v & 1 << 4 != 0 {
            self.ready = true;
        }
    }
    fn empty(&mut self) {
        self.tx.clear();
        self.rx.clear();
        (self.ready, self.rx_full) = (false, false);
    }
    fn read_ctrl(&self) -> u32 {
        self.ctrl | (self.ready as u32) << 5 | (self.rx_full as u32) << 6
    }
    fn write_dma(&mut self, v: u32) {
        if v & 1 << 29 != 0 {
            self.fetched = None;
            self.empty();
        }
        self.dma = v & !(3 << 29);
    }
    fn fifo(&mut self) -> u32 {
        (0..4).fold(0, |v, i| {
            v | (self.rx.pop_front().unwrap_or(0) as u32) << (8 * i)
        })
    }
}

/// An interrupt endpoint
#[derive(Default)]
struct Small {
    lanes: u32,
    tx: Vec<u8>,
    ready: bool,
}
/// Endpoint 7, isochronous, for sound
#[derive(Default)]
struct Sound {
    ctl: u32,
    lanes: u32,
    queue: VecDeque<u8>,
    dma: u32,
    dma_addr: u32,
    /// The DMA has fetched its data
    fetched: bool,
}
const SOUND: u8 = 7;
/// Flags in +0x400
const SOUND_SENT: u32 = 1 << 23;
const SOUND_DMA_SENT: u32 = 1 << 25;
/// `rEP7CTL`: on, and valid
const SOUND_ON: u32 = 9;
const SOUND_QUEUE: usize = 256;

impl Sound {
    /// The packet for one frame, and the flags that come with it
    fn give(&mut self, largest: usize) -> Option<(Vec<u8>, u32)> {
        if self.ctl & SOUND_ON != SOUND_ON || self.queue.is_empty() {
            return None;
        }
        let n = self.queue.len().min(largest);
        let d = self.queue.drain(..n).collect();
        if !self.fetched {
            return Some((d, SOUND_SENT));
        }
        if !self.queue.is_empty() {
            return Some((d, SOUND_SENT));
        }
        (self.fetched, self.dma) = (false, 0);
        Some((d, SOUND_SENT | SOUND_DMA_SENT))
    }
}

/// Endpoint 5, isochronous, for video. The first DMA channel is its own while bit 0 of +0x160 is 1.
#[derive(Default)]
struct Video {
    on: bool,
    own_dma: bool,
    /// What the DMA has still to bring
    coming: Option<VecDeque<u8>>,
    queue: VecDeque<u8>,
    /// The picture has no more than what is in the queue
    ended: bool,
    /// Bit 0 of the header, which changes with each picture
    picture: u8,
}
const VIDEO: u8 = 5;
/// A packet has gone: the stock webcam waits for one before it marks the end of a picture
const VIDEO_SENT: u32 = 1 << 21;
const VIDEO_DMA_SENT: u32 = 1 << 24;
const VIDEO_QUEUE: usize = 4096;
const VIDEO_HEADER: usize = 12;
/// The interface whose setting gives the packet size
const VIDEO_INTERFACE: u32 = 1;

impl Video {
    /// Fills the queue. Whether the DMA is done with that.
    fn pump(&mut self) -> bool {
        let Some(d) = &mut self.coming else {
            return false;
        };
        let n = d.len().min(VIDEO_QUEUE - self.queue.len());
        self.queue.extend(d.drain(..n));
        let done = d.is_empty();
        if done {
            self.coming = None;
        }
        done
    }
    fn give(&mut self, largest: usize) -> Option<Vec<u8>> {
        if !self.on {
            return None;
        }
        // Bit 7 is always 1; 1: the last packet of a picture
        let mut d = vec![0; VIDEO_HEADER];
        (d[0], d[1]) = (VIDEO_HEADER as u8, 0x80 | self.picture);
        let room = largest - VIDEO_HEADER;
        if self.ended || self.queue.len() >= room {
            let n = self.queue.len().min(room);
            d.extend(self.queue.drain(..n));
        }
        if self.ended && self.queue.is_empty() {
            d[1] |= 2;
            self.ended = false;
            self.picture ^= 1;
        }
        Some(d)
    }
}

/// Number, control register, length of its queue, its flag. Data are at +8, the bytes that count at +0xC
const SMALL: [(u8, u32, usize, u32); 3] = [
    (3, 0x374, 64, 1 << 14),
    (4, 0x100, 32, 1 << 20),
    (6, 0x180, 8, 1 << 22),
];
/// Endpoints whose stall is bits 0 to 3 of `rUDC_STALL_CTRL`; bits 8 to 11 end it
const STALLS: std::ops::Range<u32> = 0..4;

#[derive(Default)]
pub struct Usb {
    pair: Pair,
    /// The DMA register of the pair 8, 9: it tells that the queue is empty, for which the stock firmware waits
    dma_89: u32,
    small: [Small; 3],
    sound: Sound,
    /// +0x580 and +0x584
    sound_out: [u32; 2],
    video: Video,
    /// A bit for each endpoint
    stalled: u32,
    // Control pipe
    ep0: u32,
    ep0_lanes: u32,
    ep0_count: u32,
    ep0_tx: Vec<u8>,
    ep0_rx: VecDeque<u8>,
    setup: VecDeque<u32>,
    /// What the controller answers by itself: the data, then the status
    own: Option<Vec<u8>>,
    // Flags and enables of +0x400, +0x410, +0x420, +0x88
    flags: [u32; 4],
    enables: [u32; 4],
    // Link
    control: u32,
    set0: Option<u32>,
    set1: u32,
    transceiver_off: bool,
    /// CPU clock cycles after the transceiver is switched on during which the controller has no clock: what is written is lost, a
    /// reset too, and all reads 0. 0 unless a test sets it: a GUESS, from the 10 ms that the stock firmware waits there.
    pub transceiver_start: u64,
    starting: u64,
    started: bool,
    high_speed: bool,
    address: u8,
    configuration: u8,
    interfaces: u32,
    phy: std::collections::HashMap<u8, u8>,
    phy_word: u32,
    /// A computer is at the other end of the cable, not a charger
    pub computer: bool,
    pub host: Host,
}

const LINK: usize = 0;
const REQUESTS: usize = 1;
const DMA: usize = 3;
/// Offsets of a flag register, and of its enable
const FLAGS: [(u32, u32); 4] = [(0x400, 0x404), (0x410, 0x414), (0x420, 0x424), (0x88, 0x84)];

/// The bytes of `v` that count
fn chosen(v: u32, lanes: u32) -> Vec<u8> {
    let d = v.to_le_bytes().into_iter().enumerate();
    d.filter(|(i, _)| lanes >> i & 1 != 0)
        .map(|b| b.1)
        .collect()
}

/// What the computer does to the device
impl Usb {
    /// The computer sees a device, and of which speed
    pub fn connected(&self) -> bool {
        self.started
            && !self.transceiver_off
            && self.control & DISCONNECT == 0
            && self.set0.is_some_and(|v| v & 1 == 0)
    }
    pub fn full_speed_only(&self) -> bool {
        self.set1 & 1 << 4 != 0
    }
    pub fn bus_reset(&mut self, speed: Speed) {
        self.high_speed = speed == Speed::High;
        (self.address, self.configuration, self.interfaces) = (0, 0, 0);
        (self.stalled, self.own) = (0, None);
        self.setup.clear();
        self.ep0 &= !(SETUP_THERE | IN_VALID | OUT_VALID | EP0_ON);
        self.flags[LINK] |= RESET | RESET_END;
    }
    pub fn suspend(&mut self) {
        self.flags[LINK] |= SUSPEND;
    }
    pub fn resume(&mut self) {
        self.flags[LINK] |= RESUME;
    }
    pub fn address(&self) -> u8 {
        self.address
    }
    fn largest_bulk(&self) -> usize {
        if self.high_speed {
            512
        } else {
            64
        }
    }
    /// A set-up packet is always taken.
    pub fn take_setup(&mut self, d: [u8; 8]) {
        self.stalled &= !1;
        self.ep0 &= !(IN_VALID | OUT_VALID);
        if (d[0], d[1]) == (1, 11) && d[2] > 7 {
            // Refused (seen), by the controller itself (inferred)
            self.own = None;
            self.stalled |= 1;
            return;
        }
        self.own = self.answers(d);
        if self.own.is_none() {
            let word = |i: usize| u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]);
            self.setup = [word(0), word(4)].into();
            self.ep0 |= SETUP_THERE;
            self.flags[LINK] |= SETUP;
        }
    }
    /// The standard requests that the controller serves without the program
    fn answers(&mut self, d: [u8; 8]) -> Option<Vec<u8>> {
        let (value, index) = (d[2], d[4]);
        let endpoint = 1u32 << (index & 15);
        Some(match (d[0], d[1]) {
            (0, 5) => {
                // In force after the status stage on a real bus. There is one device here, so it makes no difference
                self.address = value & 0x7f;
                self.flags[REQUESTS] |= SET_ADDRESS;
                vec![]
            }
            (0, 9) => {
                (self.configuration, self.interfaces, self.stalled) = (value, 0, 0);
                self.flags[LINK] |= CONFIGURED;
                vec![]
            }
            (0x80, 8) => vec![self.configuration],
            (0x80, 0) => vec![(self.set1 & 1) as u8, 0],
            (0x81, 0) => vec![0, 0],
            (0x82, 0) => vec![(self.stalled & endpoint != 0) as u8, 0],
            (0x81, 10) => vec![(self.interfaces >> (4 * (index & 7)) & 15) as u8],
            (1, 11) => {
                let shift = 4 * (index & 7);
                self.interfaces = self.interfaces & !(15 << shift) | (value as u32 & 15) << shift;
                self.flags[REQUESTS] |= SET_INTERFACE;
                vec![]
            }
            (2, 1) => {
                self.stalled &= !endpoint;
                self.flags[REQUESTS] |= if endpoint == 1 {
                    CLEARED_EP0
                } else {
                    CLEARED_EPX
                };
                self.flags[LINK] |= HOST_CLEARS_STALL;
                vec![]
            }
            (2, 3) => {
                self.stalled |= endpoint;
                vec![]
            }
            (0, 1 | 3) => vec![],
            _ => return None,
        })
    }
    /// The computer asks for a packet.
    pub fn give(&mut self, endpoint: u8) -> Answer {
        if self.stalled >> endpoint & 1 != 0 {
            return Answer::Stall;
        }
        if endpoint == 0 {
            if let Some(d) = self.own.take() {
                return Answer::Data(d);
            }
            let ready = DIRECTION_IN | IN_VALID | EP0_ON;
            if self.ep0 & ready != ready {
                return Answer::Nak;
            }
            self.ep0 &= !IN_VALID;
            self.flags[LINK] |= EP0_IN;
            let mut d = std::mem::take(&mut self.ep0_tx);
            d.truncate(self.ep0_count as usize);
            return Answer::Data(d);
        }
        let largest = self.largest_bulk();
        if let Some(i) = SMALL.iter().position(|s| s.0 == endpoint) {
            if !std::mem::take(&mut self.small[i].ready) {
                return Answer::Nak;
            }
            self.flags[LINK] |= SMALL[i].3;
            return Answer::Data(std::mem::take(&mut self.small[i].tx));
        }
        let pair = &mut self.pair;
        if endpoint != 1 || pair.ctrl & BULK_IN_ON == 0 {
            return Answer::Nak;
        }
        if let Some(q) = &mut pair.fetched {
            let n = q.len().min(largest);
            let d = q.drain(..n).collect();
            if q.is_empty() {
                (pair.fetched, pair.dma) = (None, 0);
                pair.ctrl &= !BULK_IN_ON;
                self.flags[LINK] |= DMA_SENT;
            }
            return Answer::Data(d);
        }
        if !std::mem::take(&mut pair.ready) {
            return Answer::Nak;
        }
        pair.ctrl &= !BULK_IN_ON;
        self.flags[LINK] |= BULK_SENT;
        Answer::Data(std::mem::take(&mut pair.tx))
    }
    /// The computer asks for a packet of an isochronous endpoint, once in each frame. None may come.
    pub fn give_isochronous(&mut self, endpoint: u8, largest: usize) -> Option<Vec<u8>> {
        if endpoint == VIDEO {
            let most = if self.high_speed { 1024 } else { 512 };
            let size = match self.interfaces >> (4 * VIDEO_INTERFACE) & 15 {
                n @ 1..=3 => most.min(128 << n),
                _ => return None,
            };
            let d = self.video.give(size);
            if d.is_some() {
                self.flags[LINK] |= VIDEO_SENT;
            }
            self.pump_video();
            return d.filter(|d| d.len() <= largest);
        }
        let (d, flags) = (endpoint == SOUND)
            .then_some(&mut self.sound)?
            .give(largest)?;
        self.flags[LINK] |= flags;
        Some(d)
    }
    fn pump_video(&mut self) {
        if self.video.pump() {
            self.pair.dma = 0;
            self.flags[LINK] |= VIDEO_DMA_SENT;
        }
    }
    /// The computer sends a packet.
    pub fn take(&mut self, endpoint: u8, d: &[u8]) -> Answer {
        if self.stalled >> endpoint & 1 != 0 {
            return Answer::Stall;
        }
        if endpoint == 0 {
            if self.own.take().is_some() {
                return Answer::Ack;
            }
            if self.ep0 & (DIRECTION_IN | OUT_VALID | EP0_ON) != EP0_ON {
                return Answer::Nak;
            }
            self.ep0_rx = d.iter().copied().collect();
            self.ep0_count = d.len() as u32;
            self.ep0 |= OUT_VALID;
            self.flags[LINK] |= EP0_OUT;
            return Answer::Ack;
        }
        let pair = &mut self.pair;
        if endpoint != 2 || pair.ctrl & BULK_OUT_ON == 0 || pair.rx_full {
            return Answer::Nak;
        }
        pair.rx = d.iter().copied().collect();
        pair.rx_len = d.len() as u32;
        pair.rx_full = true;
        if pair.dma & (START | TO_MEMORY) != START | TO_MEMORY {
            pair.ctrl &= !BULK_OUT_ON;
            self.flags[LINK] |= BULK_RECEIVED;
        }
        Answer::Ack
    }
}

impl Usb {
    pub fn advance(&mut self, cycles: u64, hz: u64) {
        self.starting = self.starting.saturating_sub(cycles);
        if self.computer {
            let mut host = std::mem::take(&mut self.host);
            host.advance(self, cycles, hz);
            self.host = host;
        }
    }
    pub fn pending(&self) -> bool {
        (0..4).any(|i| self.flags[i] & self.enables[i] != 0)
    }
    /// 0xD0000000+0x8 was written: bits 8 and 15 switch the transceiver off.
    pub fn transceiver(&mut self, v: u32) {
        let off = v & 0x8100 != 0;
        if self.transceiver_off && !off {
            self.starting = self.transceiver_start;
        }
        // Without its clock the controller must be reset again
        self.started &= !off || self.transceiver_start == 0;
        self.transceiver_off = off;
    }
    /// What the DMA has to do now
    pub fn transfer(&mut self) -> Option<Copy> {
        let s = &self.sound;
        if s.dma & START != 0 && !s.fetched {
            return Some(Copy::Sound(s.dma_addr, (s.dma & LENGTH) as usize));
        }
        let p = &mut self.pair;
        if p.dma & START == 0 {
            return None;
        }
        let left = p.dma & LENGTH;
        if p.dma & TO_MEMORY == 0 {
            let asked = p.fetched.is_none() && self.video.coming.is_none();
            return asked.then_some(Copy::FromMemory(p.dma_addr, left as usize));
        }
        if !p.rx_full {
            return None;
        }
        let d: Vec<u8> = p.rx.drain(..).take(left as usize).collect();
        p.rx_full = false;
        let to = p.dma_addr;
        p.dma_addr += d.len() as u32;
        p.dma -= d.len() as u32;
        if p.dma & LENGTH == 0 {
            p.dma = 0;
            p.ctrl &= !BULK_OUT_ON;
            self.flags[DMA] |= DMA_RECEIVED;
        }
        Some(Copy::ToMemory(to, d))
    }
    /// The answer to `Copy::FromMemory`
    pub fn fetched(&mut self, d: Vec<u8>) {
        if self.video.own_dma {
            self.video.coming = Some(d.into());
            return self.pump_video();
        }
        self.pair.fetched = Some(d.into());
    }

    /// The answer to `Copy::Sound`
    pub fn sound_fetched(&mut self, d: Vec<u8>) {
        self.sound.queue.extend(d);
        self.sound.fetched = true;
    }

    fn reset(&mut self) {
        let (computer, off) = (self.computer, self.transceiver_off);
        let host = std::mem::take(&mut self.host);
        *self = Usb {
            computer,
            host,
            transceiver_off: off,
            transceiver_start: self.transceiver_start,
            started: true,
            phy: std::mem::take(&mut self.phy),
            ..Default::default()
        };
    }

    pub fn read(&mut self, o: u32, old: u32) -> Option<(u32, Model)> {
        if self.starting > 0 {
            return Some((0, Model::Modelled));
        }
        if let Some(i) = FLAGS.iter().position(|r| r.0 == o || r.1 == o) {
            let set = if FLAGS[i].0 == o {
                &self.flags
            } else {
                &self.enables
            };
            return Some((set[i], Model::Modelled));
        }
        let p = &mut self.pair;
        let v = match o {
            8 => self.sound.dma,
            0xc => self.sound.dma_addr,
            // Interface 3's setting stands in its place of `rEPIFALTIF` here too; the read pointer stays 0 (seen)
            0x1c0 => self.sound.ctl | self.interfaces & 0xf000,
            0x1c4 => 0,
            0x1c8 => self.sound.queue.len() as u32,
            0x1d0 => self.sound.lanes,
            0 => p.dma | EMPTY_DONE,
            4 => p.dma_addr,
            0x10 => self.dma_89,
            0x14 | 0x18 | 0x1c | 0x500..0x580 | 0x588 => 0,
            0x580 | 0x584 => self.sound_out[(o >> 2 & 1) as usize],
            0x590 => 0x1E61_8B2C,
            0x20 => old & !1,
            0x24 => self.phy_word,
            0x80 => self.control,
            0x148 => old & !2 | (self.video.ended as u32) << 1,
            0x174 => self.interfaces,
            0x330 => p.read_ctrl(),
            // Bit 2, which half is current: always 0
            0x334 => p.halves & !4,
            0x370 => p.fifo(),
            0x39c => p.rx_len & 0xff,
            0x3a0 => p.rx_len >> 8,
            0x348 => {
                self.ep0 &= !(SETUP_THERE * (self.setup.len() < 2) as u32);
                self.setup.pop_front().unwrap_or(0)
            }
            0x34c => self.ep0,
            0x350 => self.ep0_count,
            0x354 => (0..4).fold(0, |v, i| {
                v | (self.ep0_rx.pop_front().unwrap_or(0) as u32) << (8 * i)
            }),
            0x3b0 => self.set0.unwrap_or(1),
            0x3b4 => self.set1,
            0x3b8 => {
                // Bit 0 stays 0 with a cable in, bit 5 is 1 while the bus lives (seen on the camera)
                (self.computer as u32) << 5
                    | (!self.high_speed as u32) << 1
                    | ((self.configuration != 0) as u32) << 6
            }
            0x3bc => 0,
            0x3f4 => self.address as u32,
            _ => return None,
        };
        Some((v, Model::Modelled))
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        if self.starting > 0 {
            return Model::Modelled;
        }
        if let Some(i) = FLAGS.iter().position(|r| r.0 == o || r.1 == o) {
            if FLAGS[i].0 == o {
                self.flags[i] &= !v;
            } else {
                self.enables[i] = v;
            }
            return Model::Modelled;
        }
        if let Some(i) = SMALL.iter().position(|s| (s.1..s.1 + 16).contains(&o)) {
            let s = &mut self.small[i];
            match o - SMALL[i].1 {
                0 => s.ready |= v & 9 == 9,
                8 => {
                    s.tx.extend(chosen(v, s.lanes));
                    s.tx.truncate(SMALL[i].2);
                }
                0xc => s.lanes = v,
                _ => return Model::Unmodelled,
            }
            return Model::Modelled;
        }
        let p = &mut self.pair;
        match o {
            8 => {
                // Bit 30 empties it, and is 0 again when that is done
                if v & EMPTY_DONE != 0 {
                    self.sound.fetched = false;
                }
                self.sound.dma = v & !EMPTY_DONE;
            }
            0xc => self.sound.dma_addr = v,
            0x1c0 => {
                self.sound.ctl = v & !0xf000;
                if v & 1 << 7 != 0 {
                    self.sound.queue.clear();
                }
            }
            0x1cc => {
                let s = &mut self.sound;
                // While it is off the queue takes nothing (seen)
                if s.ctl & 1 != 0 {
                    s.queue.extend(chosen(v, s.lanes));
                }
                s.queue.truncate(SOUND_QUEUE);
            }
            0x1d0 => self.sound.lanes = v,
            0 => {
                // One that is switched off half-way is lost, and never tells
                if v & START == 0 {
                    self.video.coming = None;
                }
                p.write_dma(v)
            }
            4 => p.dma_addr = v,
            0x10 => self.dma_89 = (v & 1 << 29) << 1,
            0x14 | 0x18 | 0x1c | 0x500..0x580 => {}
            0x580 | 0x584 => self.sound_out[(o >> 2 & 1) as usize] = v,
            0x20 if v & 1 != 0 => {
                let n = (self.phy_word >> 8) as u8;
                if v & 2 != 0 {
                    self.phy.insert(n, self.phy_word as u8);
                }
                let value = self.phy.get(&n).copied().unwrap_or(0);
                self.phy_word = self.phy_word & !0xff | value as u32;
            }
            0x20 => {}
            0x24 => self.phy_word = v,
            0x80 => {
                if v & SOFT_RESET != 0 {
                    self.reset();
                }
                self.control = v & !SOFT_RESET;
            }
            0x330 => p.write_ctrl(v),
            0x334 => p.halves = v,
            0x398 => p.lanes = v,
            0x370 => p.tx.extend(chosen(v, p.lanes)),
            0x340 => self.ep0_lanes = v,
            0x34c => {
                let status = SETUP_THERE | IN_VALID | OUT_VALID;
                self.ep0 = self.ep0 & status | v & (DIRECTION_IN | EP0_ON);
                if v & 1 << 3 != 0 {
                    self.ep0 |= IN_VALID;
                }
                if v & 1 << 5 != 0 {
                    self.ep0 &= !OUT_VALID;
                    self.ep0_rx.clear();
                }
            }
            0x350 => {
                self.ep0_count = v;
                if v == 0 {
                    self.ep0_tx.clear();
                }
            }
            0x354 => self.ep0_tx.extend(chosen(v, self.ep0_lanes)),
            0x3b0 => self.set0 = Some(v),
            0x3b4 => self.set1 = v,
            0x3bc => {
                for e in STALLS {
                    if v >> (8 + e) & 1 != 0 {
                        self.stalled &= !(1 << e);
                    }
                    if v >> e & 1 != 0 {
                        self.stalled |= 1 << e;
                    }
                }
            }
            0x140 if v & 2 != 0 => {
                self.video.queue.clear();
                self.video.ended = false;
            }
            0x148 => self.video.ended |= v & 2 != 0,
            0x150 => self.video.on = v & 1 != 0,
            0x160 => self.video.own_dma = v & 1 != 0,
            0x28 | 0x140 | 0x144 | 0x14c | 0x200 | 0x358 | 0x3c0 => {}
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }
}
