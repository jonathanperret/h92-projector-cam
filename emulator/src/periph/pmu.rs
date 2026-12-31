//! EXT_RTC, 0xC0050000: a window on the 8-bit registers of another block, which keeps the time while the camera is off
//! (inferred from the BootROM keeping a signature there and the stock firmware its time). IRQ 0x23.
//! Read in the BootROM (0x2672 read, 0x26B8 write) and the stock firmware (0x13BF4, 0x13E34). The names are those of
//! the
//! maker's driver for related chips (drv_l1_rtc.h, .c), which does the same at 0xC0090000: the "external" clock.
//! +0x04 R_EXT_RTC_ADDR, +0x08 R_EXT_RTC_WR_DATA, +0x0C R_EXT_RTC_REQ (1 write, 2 read), +0x10 R_EXT_RTC_READY: bit 0 =
//! done, +0x14 R_EXT_RTC_RD_DATA.
//!
//! The registers behind it, read in the stock firmware; the same facts are in docs/hardware/soc/clocks-power.md:
//! 0x00 R_EXTRTC_CTRL: bit 4 = busy; the stock firmware waits for 0 after most writes (0x13EFC)
//! 0x10-0x15 R_EXTRTC_LOAD_TIME0 to 5: new value of the counter, lowest byte first (0x14438). Read, they give the
//!      counter as it is (seen)
//! 0x21-0x25 R_EXTRTC_ALARM0 to 4: bits 47-8 of the counter value that sets status bit 1 (0x140B0). 0x20, taken here as
//!      bits 7-0, is never written
//! 0x30-0x35 R_EXTRTC_TIME0 to 5: the counter, 48 bits, 32768 a second (0x13C44)
//! 0x40 R_EXTRTC_INT_STATUS, 0x50 R_EXTRTC_INT_ENABLE: bit 1 alarm; bits 0 and 2 have handlers too (0x13F44): a second and
//!      a wake-up in the maker's driver. The stock firmware enables bit 2 before it switches off with an alarm set
//! (0x646A0);
//!      With both, the alarm switches the camera on and sets both flags; with bit 1 alone it sets its flag only (seen)
use crate::log::Model;

const BUSY: u8 = 1 << 4;
const ALARM: u8 = 1 << 1;
const WAKE: u8 = 1 << 2;
/// Counts a second: the stock firmware divides by 32768 (0x13D70)
const HZ: u64 = 32768;
const COUNTER_MASK: u64 = (1 << 48) - 1;

pub struct Pmu {
    /// GUESS: all 0 without a battery. The BootROM takes 0 in registers 2, 4, 5 and 6 as a first power-on and fills them.
    pub regs: [u8; 256],
    index: u8,
    wdata: u8,
    rdata: u8,
    counter: u64,
    /// Fraction of a count, in units of 1/(CPU clock)
    frac: u64,
    /// For tests of programs that wait: bit 0 of R_EXT_RTC_READY stays 0, and no access is made. Nothing shows that the
    /// chip does this.
    pub stuck: bool,
}

impl Default for Pmu {
    fn default() -> Self {
        Pmu {
            regs: [0; 256],
            index: 0,
            wdata: 0,
            rdata: 0,
            counter: 0,
            frac: 0,
            stuck: false,
        }
    }
}

impl Pmu {
    /// Sets the counter as if the camera's battery had kept it: seconds, see `rtc::counter_seconds`.
    pub fn set_seconds(&mut self, seconds: u64) {
        self.counter = (seconds * HZ) & COUNTER_MASK;
    }
    pub fn seconds(&self) -> u64 {
        self.counter / HZ
    }

    /// Time passes while the camera is off. Stops at an alarm that switches it on, and gives true.
    pub fn sleep(&mut self, seconds: f64) -> bool {
        let ticks = (seconds * HZ as f64) as u64;
        let alarm = self.six_bytes(0x20);
        let enabled = self.regs[0x50];
        let comes = enabled & ALARM != 0 && self.counter < alarm && alarm <= self.counter + ticks;
        let wakes = comes && enabled & WAKE != 0;
        if comes {
            self.regs[0x40] |= enabled & (ALARM | WAKE);
        }
        if wakes {
            self.counter = alarm;
        } else {
            self.counter = (self.counter + ticks) & COUNTER_MASK;
        }
        wakes
    }
    /// Advances the counter; gives the number of whole seconds that ended.
    pub fn advance(&mut self, cycles: u64, hz: u64) -> u64 {
        self.frac += cycles * HZ;
        let ticks = self.frac / hz;
        self.frac %= hz;
        // GUESS: the alarm is the moment the counter reaches the value, and is lost if not enabled then. Known to be too
        // simple: on the camera an alarm set 0.25 s ahead came after 0.03 to 0.11 s, or not within 0.4 s (seen). The
        // rule is not known.
        let alarm = self.six_bytes(0x20);
        if self.regs[0x50] & ALARM != 0 && self.counter < alarm && alarm <= self.counter + ticks {
            self.regs[0x40] |= ALARM;
        }
        let before = self.seconds();
        self.counter += ticks;
        let seconds = self.seconds() - before;
        self.counter &= COUNTER_MASK;
        seconds
    }
    fn six_bytes(&self, at: usize) -> u64 {
        self.regs[at..at + 6]
            .iter()
            .rev()
            .fold(0, |v, b| v << 8 | *b as u64)
    }

    fn get(&mut self) {
        let n = self.index as usize;
        if n == 0x30 {
            // GUESS: reading the lowest byte holds the others still. The stock firmware reads it first, and only once.
            self.regs[0x30..0x36].copy_from_slice(&self.counter.to_le_bytes()[..6]);
        }
        self.rdata = match n {
            0x10..=0x15 => self.counter.to_le_bytes()[n - 0x10],
            _ => self.regs[n],
        };
    }
    fn put(&mut self) {
        let v = self.wdata;
        let r = &mut self.regs[self.index as usize];
        match self.index {
            0 => *r = v & !BUSY, // never busy: no delay is modelled
            0x30..=0x35 => {}
            // GUESS: a 0 clears a bit, a 1 leaves it. The handler clears with 0; 0x64620 writes what it read with
            // bits 5-0 set, which would raise every interrupt if a 1 set the bit.
            0x40 => *r &= v,
            _ => *r = v,
        }
        if self.index == 0x15 {
            // GUESS: the last byte the stock firmware writes puts all six in the counter.
            self.counter = self.six_bytes(0x10);
            self.frac = 0;
        }
    }
    pub fn pending(&self) -> bool {
        self.regs[0x40] & self.regs[0x50] != 0
    }

    pub fn read(&self, o: u32, _old: u32) -> Option<(u32, Model)> {
        match o {
            0x10 => Some((!self.stuck as u32, Model::Modelled)), // always done: no delay is modelled
            // Most of the block behind is a plain memory here.
            0x14 => Some((
                self.rdata as u32,
                match self.index {
                    0x10..=0x15 | 0x20..=0x25 | 0x30..=0x35 | 0x50 => Model::Modelled,
                    _ => Model::Guess,
                },
            )),
            _ => None,
        }
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            4 => self.index = v as u8,
            8 => self.wdata = v as u8,
            0xc if self.stuck => {}
            0xc => {
                // The write routine keeps the old bits (it ORs 1), so a write can come with bit 1 still set.
                if v & 1 != 0 {
                    self.put();
                } else if v & 2 != 0 {
                    self.get();
                }
            }
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }
}
