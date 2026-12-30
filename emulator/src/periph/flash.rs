//! The SPI NOR flash, Puya P25Q64 or P25D64SH class, 8 MiB. Works on a copy in memory: the dump on disk is never
//! written. Commands: those the stock firmware sends, with their usual meaning on 25-series chips.
//!
//! The stock firmware compares the security registers (command 0x48) with a value it derives from the unique number
//! (0x4B), once at start (read, 0x71250). When they do not match it limits the menus to 8 drawn objects (0x6EE00),
//! which leaves two icons on the home screen. Both were read from the camera (tools/read_identity.py) and are given
//! with `set_identity`; without them these commands read as nothing.

pub struct Flash {
    pub data: Vec<u8>,
    unique: Vec<u8>,
    security: Vec<u8>,
    status: u8,
    selected: bool,
    cmd: u8,
    /// Bytes received since the chip select fell
    n: usize,
    addr: u32,
    /// Commands with no model
    pub unknown: Vec<u8>,
    /// How many times the status reads "busy" after an erase or a program: 0, no busy time, unless a test sets it
    pub busy_reads: u32,
    busy: u32,
    /// Erase and program take the time that the data sheet gives as usual, and meanwhile the chip obeys nothing but the
    /// reading of its status, and the window at 0xB0000000 reads 0xFF. Off unless a test sets it: an update writes the
    /// whole chip, which would take more than a minute of the camera's time.
    pub timed: bool,
    /// CPU clock cycles until the erase or the program is over
    left: u64,
    hz: u64,
    /// For tests: the next erase or program never ends
    pub stuck: bool,
    /// What it answers to 0x9F
    pub id: [u8; 3],
    /// For tests: a byte that neither erase nor program changes
    pub broken: Option<usize>,
    /// For tests: the volatile block protection, bits 6 to 2 of the status; with any of them, all is protected here
    pub protection: u8,
    /// Reads through the window while the chip was busy
    pub window_too_early: u64,
    /// Commands sent while the chip was busy, which a chip does not obey; unless `timed` they are only counted
    pub too_early: u32,
    pub erases: u32,
    pub programs: u32,
}

/// From the P25D64SH data sheet, not read from the chip.
pub const ID: [u8; 3] = [0x85, 0x60, 0x17];

impl Flash {
    pub fn new(data: Vec<u8>) -> Self {
        Flash {
            data,
            unique: vec![],
            security: vec![],
            status: 0,
            selected: false,
            cmd: 0,
            n: 0,
            addr: 0,
            unknown: vec![],
            busy_reads: 0,
            busy: 0,
            timed: false,
            left: 0,
            hz: 0,
            stuck: false,
            id: ID,
            broken: None,
            protection: 0,
            window_too_early: 0,
            too_early: 0,
            erases: 0,
            programs: 0,
        }
    }
    pub fn advance(&mut self, cycles: u64, hz: u64) {
        self.hz = hz;
        self.left = self.left.saturating_sub(cycles);
    }
    /// Erasing or programming, by the clock
    pub fn working(&self) -> bool {
        self.left > 0
    }
    fn work(&mut self, microseconds: u64) {
        self.busy = self.busy_reads;
        self.left = match (self.stuck, self.timed) {
            (true, _) => u64::MAX,
            (_, true) => microseconds * self.hz / 1_000_000,
            _ => 0,
        };
    }
    /// What the chip answers to 0x4B (16 bytes), then its three security registers (1024 bytes each).
    pub fn set_identity(&mut self, d: &[u8]) -> Result<(), String> {
        if d.len() != 16 + 3 * 1024 {
            return Err(
                "the flash identity is 3088 bytes: unique number, security registers".into(),
            );
        }
        self.unique = d[..16].to_vec();
        self.security = d[16..].to_vec();
        Ok(())
    }
    /// Takes the chip's numbers from `old`.
    pub fn keep_identity(&mut self, old: &mut Flash) {
        self.unique = std::mem::take(&mut old.unique);
        self.security = std::mem::take(&mut old.security);
    }
    pub fn select(&mut self, on: bool) {
        if self.selected && !on {
            self.finish();
        }
        if on && !self.selected {
            self.n = 0;
        }
        self.selected = on;
    }

    /// Number of dummy bytes between the address and the data
    fn dummies(&self) -> usize {
        match self.cmd {
            0x0b | 0x3b | 0x48 | 0x6b | 0xbb => 1,
            0xeb => 3,
            _ => 0,
        }
    }

    /// One byte in each direction. The controller uses it for the dual and quad commands too: only the contents count.
    pub fn transfer(&mut self, b: u8) -> u8 {
        if !self.selected {
            return 0xff;
        }
        let n = self.n;
        self.n += 1;
        if n == 0 {
            self.cmd = b;
            self.addr = 0;
            if (self.busy > 0 || self.working()) && b != 0x05 {
                self.too_early += 1;
                if self.working() {
                    self.cmd = 0;
                    return 0xff;
                }
            }
            match b {
                0x06 => self.status |= 2,
                0x04 => self.status &= !2,
                0x01 | 0x02 | 0x03 | 0x05 | 0x0b | 0x20 | 0x35 | 0x3b | 0x48 | 0x4b | 0x60
                | 0x6b | 0x9f | 0xbb | 0xc7 | 0xd8 | 0xeb => {}
                _ if !self.unknown.contains(&b) => self.unknown.push(b),
                _ => {}
            }
            return 0xff;
        }
        match self.cmd {
            0x9f => return self.id.get(n - 1).copied().unwrap_or(0),
            0x05 => {
                let busy = self.busy > 0;
                self.busy = self.busy.saturating_sub(1);
                return self.status | self.protection | (busy || self.working()) as u8;
            }
            // Security register locks, among others: 0 on the camera (seen)
            0x35 => return 0,
            0x01 => {
                if n == 1 && self.status & 2 != 0 {
                    self.status = b & 0xfc | 2;
                }
                return 0xff;
            }
            // Four dummy bytes come first
            0x4b if n > 4 => return self.unique.get(n - 5).copied().unwrap_or(0xff),
            0x4b => return 0xff,
            _ => {}
        }
        if n <= 3 {
            self.addr = self.addr << 8 | b as u32;
            return 0xff;
        }
        let i = n - 4;
        let mask = self.data.len() - 1;
        match self.cmd {
            0x03 | 0x0b | 0x3b | 0x6b | 0xbb | 0xeb if i >= self.dummies() => {
                self.data[(self.addr as usize + i - self.dummies()) & mask]
            }
            0x48 if i >= self.dummies() => {
                // Address bits 13-12: the register, 1 to 3; bits 9-0: the byte in it
                let reg = (self.addr >> 12 & 3) as usize;
                let byte = (self.addr as usize + i - self.dummies()) & 0x3ff;
                let at = (reg * 1024 + byte).checked_sub(1024);
                at.and_then(|a| self.security.get(a))
                    .copied()
                    .unwrap_or(0xff)
            }
            0x02 if self.status & 2 != 0 && self.protection == 0 => {
                // programming only clears bits, and wraps in the 256-byte page
                let a = (self.addr as usize & !0xff | (self.addr as usize + i) & 0xff) & mask;
                if self.broken != Some(a) {
                    self.data[a] &= b;
                }
                0xff
            }
            _ => 0xff,
        }
    }

    /// Chip select rises: erases run now; only the busy time is left.
    fn finish(&mut self) {
        let len = self.data.len();
        let size = match (self.cmd, self.n) {
            (0x20, 4) => 0x1000,
            (0xd8, 4) => 0x1_0000,
            (0x60 | 0xc7, 1) => len,
            (0x02 | 0x01, _) => {
                if self.cmd == 2 && self.status & 2 != 0 && self.protection == 0 {
                    self.programs += 1;
                    self.work(1_600);
                }
                self.status &= !2;
                return;
            }
            _ => return,
        };
        if self.status & 2 != 0 && self.protection == 0 {
            let a = self.addr as usize & (len - 1) & !(size - 1);
            let kept = self.broken.map(|at| (at, self.data[at]));
            self.data[a..a + size].fill(0xff);
            if let Some((at, old)) = kept {
                self.data[at] = old;
            }
            self.status &= !2;
            self.erases += 1;
            self.work(if size == len { 256_000 } else { 16_000 });
        }
    }
}
