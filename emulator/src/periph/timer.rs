//! Eight 16-bit timers, 0xC0020000, 0x20 bytes apart. Read in the stock firmware (set-up at 0x16304, handlers from
//! 0x1634C, IRQ numbers in 0x16D98) and in the BootROM (delays at 0x24E8 and 0x2502).
//!
//! +0x00 control: bits 3-0 source A, 7-4 source B, 13 run, 14 interrupt enable, 15 overflow flag (write 1 to clear)
//! +0x08 preload, +0x10 count (up; reloads from the preload on overflow)
//!
//! Source A: 0 = clock/2, 1 = clock/256, 4 = 4096 Hz: read, from how the code works out its preloads.
//! 2 = 32768 Hz, 3 = 8192 Hz. All but 0 are seen on the camera, docs/hardware/examples.md, clock. The preload keeps 32
//! bits; the count is taken to have 16. Source B is ignored: the code always
//! gives 6 with the sources above.
use crate::log::Model;

const IRQ: [u32; 8] = [0x39, 0x31, 0x2a, 0x29, 0x32, 0x1c, 0x18, 0x17];

#[derive(Default, Clone)]
struct Timer {
    ctrl: u32,
    preload: u32,
    count: u32,
    /// Fraction of a tick, in units of 1/(CPU clock) (or of 1/256 tick)
    frac: u64,
    regs: [u32; 8],
    /// Overflows not yet collected with `overflows`
    overflows: u64,
}

impl Timer {
    /// Ticks for each cycle of a CPU clock of `hz`: numerator and denominator
    fn source(&self, hz: u64) -> Option<(u64, u64)> {
        Some(match self.ctrl & 15 {
            0 => (1, 2),
            1 => (1, 256),
            2 => (32768, hz),
            3 => (8192, hz),
            4 => (4096, hz),
            _ => return None,
        })
    }
}

#[derive(Default)]
pub struct Timers {
    t: [Timer; 8],
}

impl Timers {
    pub fn advance(&mut self, cycles: u64, hz: u64) {
        for t in &mut self.t {
            if t.ctrl & 1 << 13 == 0 {
                continue;
            }
            let Some((num, den)) = t.source(hz) else {
                continue; // unknown source: the timer stands still
            };
            t.frac += cycles * num;
            let ticks = t.frac / den;
            t.frac %= den;
            let mut c = t.count as u64 + ticks;
            if c > 0xffff {
                let preload = t.preload as u64 & 0xffff;
                let period = 0x10000 - preload;
                t.overflows += 1 + (c - 0x10000) / period;
                c = preload + (c - 0x10000) % period;
                t.ctrl |= 1 << 15;
            }
            t.count = c as u32;
        }
    }
    /// How many times a second timer `n` overflows, running or not
    pub fn rate(&self, n: usize, hz: u64) -> Option<u64> {
        let (num, den) = self.t[n].source(hz)?;
        let period = 0x10000 - (self.t[n].preload as u64 & 0xffff);
        Some(hz * num / (den * period))
    }
    /// How many times timer `n` has overflowed since the last call.
    pub fn overflows(&mut self, n: usize) -> u64 {
        std::mem::take(&mut self.t[n].overflows)
    }
    pub fn read(&self, o: u32) -> Option<(u32, Model)> {
        let t = self.t.get(o as usize / 0x20)?;
        Some(match o & 0x1f {
            0 => (
                t.ctrl,
                if t.ctrl & 15 < 5 {
                    Model::Modelled
                } else {
                    Model::Unmodelled
                },
            ),
            8 => (t.preload, Model::Modelled),
            0x10 => (t.count, Model::Modelled),
            r => (t.regs[r as usize / 4], Model::Unmodelled),
        })
    }
    pub fn write(&mut self, o: u32, v: u32, mask: u32) -> Model {
        let Some(t) = self.t.get_mut(o as usize / 0x20) else {
            return Model::Unmodelled;
        };
        match o & 0x1f {
            0 => {
                let was = t.ctrl;
                let flag = was & !(v & mask) & 1 << 15;
                t.ctrl = v & 0x7fff | flag;
                if was & 1 << 13 == 0 && v & 1 << 13 != 0 {
                    t.count = t.preload & 0xffff; // seen: starting the timer loads the preload
                    t.frac = 0;
                }
                if v & 15 >= 5 && v & 1 << 13 != 0 {
                    return Model::Unmodelled;
                }
            }
            8 => t.preload = v,
            0x10 => {} // no effect on a stopped timer (seen)
            r => {
                t.regs[r as usize / 4] = v;
                return Model::Unmodelled;
            }
        }
        Model::Modelled
    }
    /// Bit n = IRQ n
    pub fn pending(&self) -> u64 {
        self.t
            .iter()
            .zip(IRQ)
            .filter(|(t, _)| t.ctrl & 0xc000 == 0xc000)
            .fold(0, |p, (_, n)| p | 1 << n)
    }
}
