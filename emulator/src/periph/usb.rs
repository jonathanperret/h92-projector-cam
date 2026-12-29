//! 0xD1100000: the USB device controller, as far as the BootROM's bulk transfers use it. Read in the BootROM: reset
//! 0x2B58, send 0x2E04, receive 0x2F46, length received 0x301C, arm 0x3040, stall 0x30B0, events 0x30BC, set-up 0x314A.
//!
//! +0x000 DMA. Bits 23-0 length, 28 from the host to memory, 31 start; 29 empties the buffer, 30 says that it is done
//! +0x004 DMA address; +0x080 bit 18 reset, reads 0 once done; +0x084, +0x088 enable and status: bit 25 data received
//! +0x330 bulk pipes. Bit 3 received packet taken, 4 packet to send complete, 8 send enabled, 9 receive enabled
//! +0x370 bulk data, 4 bytes at a time; +0x398 which of them count, one bit each
//! +0x39C, +0x3A0 length received, low and high bytes; +0x3B8 bit 1 full speed; +0x3BC bit 1 stalls the IN pipe
//! +0x400, +0x404 status (write 1 to clear) and enable. Bits 0 bus reset, 6 packet sent, 7 packet received,
//! 15 DMA to the host done, 18 configured
//!
//! Not modelled: the control pipe. `connect` gives the two events that end the enumeration, and no more: the host's
//! requests and the descriptors are left out. Nor is time: a packet crosses at once when both sides are ready.
use crate::log::Model;
use std::collections::VecDeque;

const RESET: u32 = 1;
const SENT: u32 = 1 << 6;
const RECEIVED: u32 = 1 << 7;
const DMA_SENT: u32 = 1 << 15;
const CONFIGURED: u32 = 1 << 18;
const DMA_RECEIVED: u32 = 1 << 25;
const START: u32 = 1 << 31;
const TO_MEMORY: u32 = 1 << 28;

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
}

impl Usb {
    /// The host resets the bus, then selects the configuration.
    pub fn connect(&mut self) {
        self.status |= RESET | CONFIGURED;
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
            0x80 => old & !(1 << 18),
            0x84 => self.dma_enable,
            0x88 => self.dma_status,
            0x330 => self.bulk,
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
            0x404 => self.enable = v,
            0x410 => {}
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }
}
