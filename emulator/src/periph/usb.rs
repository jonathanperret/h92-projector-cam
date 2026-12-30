//! 0xD1100000: the USB device controller, as far as the BootROM's bulk transfers use it. Read in the BootROM: reset
//! 0x2B58, send 0x2E04, receive 0x2F46, length received 0x301C, arm 0x3040, stall 0x30B0, events 0x30BC, set-up 0x314A.
//!
//! +0x000 DMA. Bits 23-0 length, 28 from the host to memory, 31 start; 29 empties the buffer, 30 says that it is done
//! +0x004 DMA address; +0x080 bit 18 reset, reads 0 once done; +0x084, +0x088 enable and status: bit 25 data received
//! +0x010 DMA of a second pair of pipes; bits 29 and 30 as above (read in the stock firmware, 0x5C658). Not modelled
//! further
//! +0x020 registers of the transceiver (read in the stock firmware, 0x5E2F0, 0x5E318): bit 0 start, 0 when done, 1
//! write; 2 is
//! always set. +0x024 bits 15-8 number, 7-0 value. Here a plain memory
//! +0x330 bulk pipes. Bit 3 received packet taken, 4 packet to send complete, 8 send enabled, 9 receive enabled
//! +0x348 the 8 bytes of a set-up packet, 4 at a time; +0x34C control pipe, bits 1 and 2 set with a set-up packet;
//! +0x350 length, +0x354 data and +0x340 lanes of its answers (read in the stock firmware, 0x5CF7C, 0x5C704, 0x5CDC0)
//! +0x370 bulk data, 4 bytes at a time; +0x398 which of them count, one bit each
//! +0x39C, +0x3A0 length received, low and high bytes; +0x3B8 bit 1 full speed; +0x3BC bit 1 stalls the IN pipe
//! +0x400, +0x404 status (write 1 to clear) and enable. Bits 0 bus reset, 2 set-up packet, 6 packet sent, 7 packet received,
//! 15 DMA to the host done, 18 configured. IRQ 0x35, for these and for +0x88 (read in the stock firmware, 0x5E38C,
//! 0x5E404)
//!
//! Not modelled: the answers on the control pipe. `connect` gives the two events that end the enumeration, and no more:
//! the host's requests and the descriptors are left out. With `computer`, the stock firmware gets the bus reset and the
//! first request, for the device descriptor, and what it answers goes nowhere. Nor is time:
//! a packet crosses at once when both sides are ready.
use crate::log::Model;
use std::collections::VecDeque;

const RESET: u32 = 1;
const SETUP: u32 = 1 << 2;
const SENT: u32 = 1 << 6;
const RECEIVED: u32 = 1 << 7;
const DMA_SENT: u32 = 1 << 15;
const CONFIGURED: u32 = 1 << 18;
const DMA_RECEIVED: u32 = 1 << 25;
const START: u32 = 1 << 31;
const TO_MEMORY: u32 = 1 << 28;

/// GUESS: how long a computer takes to reset the bus once the controller listens, in thousandths of a second. The
/// firmware takes the lack of a reset in 2 s for a charger (read, 0x231CC).
const RESET_AFTER_MS: u64 = 100;

/// The first request of a computer: 64 bytes of the device descriptor (USB 2.0 specification, section 9.4.3)
const GET_DEVICE_DESCRIPTOR: [u32; 2] = [0x0100_0680, 0x0040_0000];

/// What the host finds on the IN pipe
#[derive(Debug, PartialEq, Eq)]
pub enum In {
    Packet(Vec<u8>),
    Stall,
}

/// A transfer that the bus must do
pub enum Copy {
    ToHost(u32, usize),
    ToMemory(u32, Vec<u8>),
}

#[derive(Default)]
pub struct Usb {
    dma: u32,
    dma_addr: u32,
    dma_enable: u32,
    dma_status: u32,
    bulk: u32,
    lanes: u32,
    enable: u32,
    status: u32,
    /// The packet being read by the code, and its length
    rx: VecDeque<u8>,
    rx_len: u32,
    rx_full: bool,
    /// The packet being written by the code
    tx: Vec<u8>,
    from_host: VecDeque<Vec<u8>>,
    pub to_host: VecDeque<In>,
    /// A computer is at the other end of the cable: it resets the bus once the controller listens
    pub computer: bool,
    /// Clock cycles since the controller began to listen, until the reset
    listening: Option<u64>,
    setup: VecDeque<u32>,
    phy: std::collections::HashMap<u8, u8>,
    phy_word: u32,
}

impl Usb {
    /// The host resets the bus, then selects the configuration.
    pub fn connect(&mut self) {
        self.status |= RESET | CONFIGURED;
    }
    pub fn advance(&mut self, cycles: u64, hz: u64) {
        if let Some(t) = &mut self.listening {
            *t += cycles;
            // The request comes after the reset has been taken, and as long after it again
            let after = hz * RESET_AFTER_MS / 1000;
            if !self.computer {
                self.listening = None;
            } else if *t >= 2 * after {
                self.listening = None;
                self.setup = GET_DEVICE_DESCRIPTOR.into();
                self.status |= SETUP;
            } else if *t >= after && *t - cycles < after {
                self.status |= RESET;
            }
        }
    }
    pub fn pending(&self) -> bool {
        self.status & self.enable != 0 || self.dma_status & self.dma_enable != 0
    }
    /// A packet from the host waits here until the code takes it.
    pub fn send(&mut self, d: &[u8]) {
        self.from_host.push_back(d.to_vec());
    }
    pub fn all_taken(&self) -> bool {
        self.from_host.is_empty() && !self.rx_full
    }
    /// The two sides meet: called after each access and each packet from the host.
    pub fn transfer(&mut self) -> Option<Copy> {
        if self.dma & START != 0 {
            let n = self.dma as usize & 0xff_ffff;
            if self.dma & TO_MEMORY == 0 {
                self.dma = 0;
                self.status |= DMA_SENT;
                return Some(Copy::ToHost(self.dma_addr, n));
            }
            let d = self.from_host.pop_front()?;
            self.dma = 0;
            self.dma_status |= DMA_RECEIVED;
            return Some(Copy::ToMemory(self.dma_addr, d));
        }
        if self.bulk & 1 << 9 != 0 && !self.rx_full {
            if let Some(d) = self.from_host.pop_front() {
                self.rx_len = d.len() as u32;
                self.rx = d.into();
                self.rx_full = true;
                self.status |= RECEIVED;
            }
        }
        None
    }

    pub fn read(&mut self, o: u32, old: u32) -> Option<(u32, Model)> {
        let v = match o {
            0 => self.dma | 1 << 30,
            4 => self.dma_addr,
            0x10 => old & !(1 << 29) | 1 << 30,
            0x20 => old & !1,
            0x24 => self.phy_word,
            0x80 => old & !(1 << 18),
            0x84 => self.dma_enable,
            0x88 => self.dma_status,
            0x330 => self.bulk,
            0x348 => self.setup.pop_front().unwrap_or(0),
            0x34c if !self.setup.is_empty() => old | 6,
            0x34c => old & !6,
            0x370 => (0..4).fold(0, |v, i| {
                v | (self.rx.pop_front().unwrap_or(0) as u32) << (8 * i)
            }),
            0x39c => self.rx_len & 0xff,
            0x3a0 => self.rx_len >> 8,
            0x3b8 | 0x410 => 0,
            0x3bc => old & !6,
            0x400 => self.status,
            0x404 => self.enable,
            _ => return None,
        };
        Some((v, Model::Modelled))
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0 => self.dma = v & !(3 << 29),
            4 => self.dma_addr = v,
            0x20 if v & 1 != 0 => {
                let n = (self.phy_word >> 8) as u8;
                if v & 2 != 0 {
                    self.phy.insert(n, self.phy_word as u8);
                }
                let value = self.phy.get(&n).copied().unwrap_or(0);
                self.phy_word = self.phy_word & !0xff | value as u32;
            }
            0x10 | 0x20 => {}
            0x24 => self.phy_word = v,
            0x80 => {}
            0x84 => self.dma_enable = v,
            0x88 => self.dma_status &= !v,
            0x330 => {
                self.bulk = v & !0x18;
                if v & 1 << 3 != 0 {
                    self.rx.clear();
                    self.rx_full = false;
                }
                if v & 1 << 4 != 0 {
                    let d = std::mem::take(&mut self.tx);
                    self.to_host.push_back(In::Packet(d));
                    self.status |= SENT;
                }
            }
            0x370 => {
                let n = (self.lanes & 15).count_ones() as usize;
                self.tx.extend(&v.to_le_bytes()[..n]);
            }
            0x398 => self.lanes = v,
            0x3bc => {
                if v & 2 != 0 {
                    self.to_host.push_back(In::Stall);
                }
            }
            0x400 => self.status &= !v,
            0x404 => {
                if v & !self.enable & RESET != 0 {
                    self.listening = Some(0);
                }
                self.enable = v;
            }
            0x340 | 0x34c | 0x350 | 0x354 | 0x410 => {}
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }
}
