//! Interrupt controller, 0xD0100000. Read in the stock firmware: handler loop at 0x1CA78, enable at 0x1C880, disable at
//! 0x1C8FC, set-up at 0x1CB10.
//!
//! +0x28 number of the pending IRQ, 0 if none (1..64); +0x2C the same for FIQ (1..4)
//! +0x30 mask of IRQs 33..64 (IRQ n is bit 64-n), +0x54 of IRQs 1..32 (bit 32-n), 1 = masked
//! +0x20 the three external lines (read, 0x1B520 to 0x1B720): bits 2-0 enable, 5-3 edge, 8-6 flags (write 1 to clear);
//!    IRQs 0x26, 0x16 and 0x15
//! +0x34 mask of the FIQs, +0x38 bit 0 = everything masked
use crate::log::Model;

pub struct IntC {
    mask: u64,
    all: bool,
    external: u32,
    /// The levels on the external lines
    levels: u32,
}

impl Default for IntC {
    fn default() -> Self {
        // GUESS: masked at reset. Both the BootROM and the stock firmware mask everything first.
        IntC {
            mask: !0,
            all: true,
            external: 0,
            levels: 0,
        }
    }
}

type R = Option<(u32, Model)>;

impl IntC {
    /// Number of the IRQ to serve. `pending` has bit n set for IRQ n (bit 0 stands for IRQ 64).
    /// The highest number wins when several are pending: seen with 0x17, 0x18 and 0x1C, in whatever order they came;
    /// for the other lines inferred.
    pub fn irq(&self, pending: u64) -> u32 {
        if self.all || pending == 0 {
            return 0;
        }
        (1..=64u32)
            .rev()
            .find(|n| pending >> (n & 63) & 1 != 0 && self.mask >> (64 - n) & 1 == 0)
            .unwrap_or(0)
    }
    /// The level on external line `n`. The flag comes with a rise if the edge bit is 1, with a fall if it is 0 (seen on
    /// line 1), also with the interrupt masked (seen). GUESS: also with the line's enable bit at 0.
    pub fn level(&mut self, n: u32, high: bool) {
        let was = self.levels >> n & 1 != 0;
        let rise = self.external >> (3 + n) & 1 != 0;
        if high != was {
            self.levels ^= 1 << n;
            if high == rise {
                self.edge(n);
            }
        }
    }
    /// The edge that external line `n` waits for has come.
    pub fn edge(&mut self, n: u32) {
        self.external |= 0x40 << n;
    }
    /// The external lines' interrupts, to add to `pending`
    pub fn external(&self) -> u64 {
        [0x26, 0x16, 0x15]
            .iter()
            .enumerate()
            .filter(|(n, _)| self.external >> n & 0x41 == 0x41)
            .map(|(_, irq)| 1 << irq)
            .sum()
    }
    pub fn read(&self, o: u32, _old: u32, pending: u64) -> R {
        Some((
            match o {
                0x28 => self.irq(pending),
                0x20 => self.external,
                0x2c => 0,
                0x30 => self.mask as u32,
                0x54 => (self.mask >> 32) as u32,
                0x38 => self.all as u32,
                _ => return None,
            },
            Model::Modelled,
        ))
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0x20 => self.external = v & 0x3f | self.external & !v & 0x1c0,
            0x30 => self.mask = self.mask & !0xffff_ffff | v as u64,
            0x54 => self.mask = self.mask & 0xffff_ffff | (v as u64) << 32,
            0x38 => self.all = v & 1 != 0,
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }
}
