//! SPI0, 0xC0090000, as the BootROM uses it: by DMA only (0x29AA), with the chip select on an ordinary pin.
//! +8 data out, +0x10 data in (DMA addresses, read). DMA request 6 = out, 7 = in (read).
//!
//! The BootROM tries three sets of pins (0x20C4), chosen by 0xC0000108 bits 15-14. The flash is taken to be on set 1:
//! inferred, the BootROM switches the flash controller off for that set alone. On the others nobody answers.
use super::flash::Flash;
use crate::log::Model;
use std::collections::{HashMap, VecDeque};

#[derive(Default)]
pub struct Spi0 {
    rx: VecDeque<u8>,
    pub expect_rx: usize,
}

fn on_flash_pins(latch: &HashMap<u32, u32>) -> bool {
    latch.get(&0xc000_0108).copied().unwrap_or(0) >> 14 & 3 == 1
}

impl Spi0 {
    pub fn read(&self, _o: u32, _old: u32) -> Option<(u32, Model)> {
        None
    }
    /// Set 1 has its chip select on bit 0 of 0xC0000064 (read, BootROM 0x28E4).
    pub fn chip_select(
        &mut self,
        f: &mut Flash,
        latch: &HashMap<u32, u32>,
        a: u32,
        old: u32,
        v: u32,
    ) {
        if a == 0xc000_0064 && (old ^ v) & 1 != 0 && on_flash_pins(latch) {
            f.select(v & 1 == 0);
        }
    }
    pub fn transfer(&mut self, f: &mut Flash, latch: &HashMap<u32, u32>, d: &[u8]) {
        let here = on_flash_pins(latch);
        self.rx.clear();
        for b in d {
            let r = if here { f.transfer(*b) } else { 0xff };
            self.rx.push_back(r);
        }
    }
    pub fn take(&mut self, n: usize) -> Vec<u8> {
        (0..n)
            .map(|_| self.rx.pop_front().unwrap_or(0xff))
            .collect()
    }
}
