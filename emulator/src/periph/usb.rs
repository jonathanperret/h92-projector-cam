//! 0xD1100000: the USB device controller. Read in the BootROM and the stock firmware, with the names of the maker's
//! kit: ../../../docs/hardware/soc/usb.md. The computer at the other end is `usb_host`.
//!
//! Not modelled: the isochronous endpoint 5, the pipe at +0x580 that receives sound, suspend by an idle bus, the bits of
//! the video header, and the meaning of the transceiver's registers.
//!
//! GUESSES: what stops at the reset of bit 18 of +0x80 is everything but the transceiver, and the device is then
//! disconnected; `rUDC_STALL_CTRL` reads 0; a set-up packet ends endpoint 0's stall and what it was sending; the
//! program does not see the requests that the controller answers. Endpoint 7, of which only the program's side is read:
//! a packet is all that its queue holds, or as much as the computer takes; bit 3 of `rEP7CTL` is then 0; it sends whatever
//! the alternate setting.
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
    /// Length bytes from this address are wanted by the pair
    FromMemory(usize, u32, usize),
    ToMemory(u32, Vec<u8>),
}

/// A pair of bulk endpoints, with the queue that they share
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

/// Where the parts of a pair are: first endpoint, bits that switch in and out on, flags of a packet sent, received
/// (+0x400 for the first pair, +0x420 for the others) and of the DMA to the host, flag of the DMA to memory (+0x88)
struct Place {
    first: u8,
    on: [u32; 2],
    flags: [u32; 3],
    to_memory: u32,
}
const PLACES: [Place; 3] = [
    Place {
        first: 1,
        on: [1 << 8, 1 << 9],
        flags: [1 << 6, 1 << 7, DMA_SENT],
        to_memory: 1 << 25,
    },
    Place {
        first: 8,
        on: [1 << 7, 1 << 8],
        flags: [1 << 4, 1 << 5, 1],
        to_memory: 1 << 29,
    },
    Place {
        first: 10,
        on: [1 << 7, 1 << 8],
        flags: [1 << 10, 1 << 11, 1 << 6],
        to_memory: 1 << 30,
    },
];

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
            self.ctl &= !(1 << 3);
            return Some((d, SOUND_SENT));
        }
        if !self.queue.is_empty() {
            return Some((d, SOUND_SENT));
        }
        (self.fetched, self.dma) = (false, 0);
        Some((d, SOUND_SENT | SOUND_DMA_SENT))
    }
}

/// Number, control register, length of its queue, its flag. Data are at +8, the bytes that count at +0xC
const SMALL: [(u8, u32, usize, u32); 3] = [
    (3, 0x374, 64, 1 << 14),
    (4, 0x100, 32, 1 << 20),
    (6, 0x180, 8, 1 << 22),
];
/// Endpoints whose stall is bits 0 to 7 of `rUDC_STALL_CTRL`
const STALLS: [u8; 8] = [0, 1, 2, 3, 8, 9, 10, 11];

#[derive(Default)]
pub struct Usb {
    pairs: [Pair; 3],
    small: [Small; 3],
    sound: Sound,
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
const NEW: usize = 2;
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
        let Some(i) = PLACES.iter().position(|p| p.first == endpoint) else {
            return Answer::Nak;
        };
        let (pair, place) = (&mut self.pairs[i], &PLACES[i]);
        if pair.ctrl & place.on[0] == 0 {
            return Answer::Nak;
        }
        if let Some(q) = &mut pair.fetched {
            let n = q.len().min(largest);
            let d = q.drain(..n).collect();
            if q.is_empty() {
                (pair.fetched, pair.dma) = (None, 0);
                pair.ctrl &= !place.on[0];
                self.flags[i.min(1) * NEW] |= place.flags[2];
            }
            return Answer::Data(d);
        }
        if !std::mem::take(&mut pair.ready) {
            return Answer::Nak;
        }
        pair.ctrl &= !place.on[0];
        self.flags[i.min(1) * NEW] |= place.flags[0];
        Answer::Data(std::mem::take(&mut pair.tx))
    }
    /// The computer asks for a packet of an isochronous endpoint, once in each frame. None may come.
    pub fn give_isochronous(&mut self, endpoint: u8, largest: usize) -> Option<Vec<u8>> {
        let (d, flags) = (endpoint == SOUND)
            .then_some(&mut self.sound)?
            .give(largest)?;
        self.flags[LINK] |= flags;
        Some(d)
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
        let Some(i) = PLACES.iter().position(|p| p.first + 1 == endpoint) else {
            return Answer::Nak;
        };
        let (pair, place) = (&mut self.pairs[i], &PLACES[i]);
        if pair.ctrl & place.on[1] == 0 || pair.rx_full {
            return Answer::Nak;
        }
        pair.rx = d.iter().copied().collect();
        pair.rx_len = d.len() as u32;
        pair.rx_full = true;
        if pair.dma & (START | TO_MEMORY) != START | TO_MEMORY {
            pair.ctrl &= !place.on[1];
            self.flags[i.min(1) * NEW] |= place.flags[1];
        }
        Answer::Ack
    }
}

impl Usb {
    pub fn advance(&mut self, cycles: u64, hz: u64) {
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
        self.transceiver_off = v & 0x8100 != 0;
    }
    /// What the DMA has to do now
    pub fn transfer(&mut self) -> Option<Copy> {
        let s = &self.sound;
        if s.dma & START != 0 && !s.fetched {
            return Some(Copy::Sound(s.dma_addr, (s.dma & LENGTH) as usize));
        }
        for (i, p) in self.pairs.iter_mut().enumerate() {
            if p.dma & START == 0 {
                continue;
            }
            let left = p.dma & LENGTH;
            if p.dma & TO_MEMORY == 0 {
                if p.fetched.is_none() {
                    return Some(Copy::FromMemory(i, p.dma_addr, left as usize));
                }
            } else if p.rx_full {
                let d: Vec<u8> = p.rx.drain(..).take(left as usize).collect();
                p.rx_full = false;
                let to = p.dma_addr;
                p.dma_addr += d.len() as u32;
                p.dma -= d.len() as u32;
                if p.dma & LENGTH == 0 {
                    p.dma = 0;
                    p.ctrl &= !PLACES[i].on[1];
                    self.flags[DMA] |= PLACES[i].to_memory;
                }
                return Some(Copy::ToMemory(to, d));
            }
        }
        None
    }
    /// The answer to `Copy::FromMemory`
    pub fn fetched(&mut self, pair: usize, d: Vec<u8>) {
        self.pairs[pair].fetched = Some(d.into());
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
            started: true,
            phy: std::mem::take(&mut self.phy),
            ..Default::default()
        };
    }

    pub fn read(&mut self, o: u32, old: u32) -> Option<(u32, Model)> {
        if let Some(i) = FLAGS.iter().position(|r| r.0 == o || r.1 == o) {
            let set = if FLAGS[i].0 == o {
                &self.flags
            } else {
                &self.enables
            };
            return Some((set[i], Model::Modelled));
        }
        let p = &mut self.pairs;
        let v = match o {
            0 | 0x10 | 0x18 => p[pair_of_dma(o)].dma | EMPTY_DONE,
            4 | 0x14 | 0x1c => p[pair_of_dma(o - 4)].dma_addr,
            8 => self.sound.dma,
            0xc => self.sound.dma_addr,
            0x1c0 => self.sound.ctl,
            0x1d0 => self.sound.lanes,
            0x20 => old & !1,
            0x24 => self.phy_word,
            0x80 => self.control,
            // Endpoint 5: never busy
            0x148 => old & !2,
            0x174 => self.interfaces,
            0x330 => p[0].read_ctrl(),
            0x500 => p[1].read_ctrl(),
            0x550 => p[2].read_ctrl(),
            // Bit 2, which half is current: always 0
            0x334 => p[0].halves & !4,
            0x504 => p[1].halves & !4,
            0x554 => p[2].halves & !4,
            0x370 => p[0].fifo(),
            0x51c => p[1].fifo(),
            0x56c => p[2].fifo(),
            0x39c => p[0].rx_len & 0xff,
            0x514 => p[1].rx_len & 0xff,
            0x564 => p[2].rx_len & 0xff,
            0x3a0 => p[0].rx_len >> 8,
            0x518 => p[1].rx_len >> 8,
            0x568 => p[2].rx_len >> 8,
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
                self.computer as u32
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
        let p = &mut self.pairs;
        match o {
            0 | 0x10 | 0x18 => p[pair_of_dma(o)].write_dma(v),
            4 | 0x14 | 0x1c => p[pair_of_dma(o - 4)].dma_addr = v,
            8 => {
                // Bit 30 empties it, and is 0 again when that is done
                if v & EMPTY_DONE != 0 {
                    self.sound.fetched = false;
                }
                self.sound.dma = v & !EMPTY_DONE;
            }
            0xc => self.sound.dma_addr = v,
            0x1c0 => {
                self.sound.ctl = v;
                if v & 1 << 7 != 0 {
                    self.sound.queue.clear();
                }
            }
            0x1cc => {
                let s = &mut self.sound;
                s.queue.extend(chosen(v, s.lanes));
                s.queue.truncate(SOUND_QUEUE);
            }
            0x1d0 => self.sound.lanes = v,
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
            0x330 => p[0].write_ctrl(v),
            0x500 => p[1].write_ctrl(v),
            0x550 => p[2].write_ctrl(v),
            0x334 => p[0].halves = v,
            0x504 => p[1].halves = v,
            0x554 => p[2].halves = v,
            0x398 => p[0].lanes = v,
            0x520 => p[1].lanes = v,
            0x570 => p[2].lanes = v,
            0x370 | 0x51c | 0x56c => {
                let p = &mut p[match o {
                    0x370 => 0,
                    0x51c => 1,
                    _ => 2,
                }];
                p.tx.extend(chosen(v, p.lanes));
            }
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
                for (i, e) in STALLS.iter().enumerate() {
                    if v >> (8 + i) & 1 != 0 {
                        self.stalled &= !(1 << e);
                    }
                    if v >> i & 1 != 0 {
                        self.stalled |= 1 << e;
                    }
                }
            }
            0x140 | 0x150 | 0x160 | 0x358 | 0x3c0 => {}
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }
}

fn pair_of_dma(o: u32) -> usize {
    match o {
        0 => 0,
        0x10 => 1,
        _ => 2,
    }
}
