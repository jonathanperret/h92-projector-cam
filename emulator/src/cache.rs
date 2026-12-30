//! The CPU's cache: 16 KiB for code and data together (data sheet), 4 ways of 256 lines of 16 bytes (read in the
//! stock firmware's routines, 0x17D64 to 0x17F58). Registers at 0xFF000000, tags at 0xF7000000. Only the CPU goes
//! through it: DMA and the other bus masters read and write the memory, so a line can be stale (seen).
//!
//! As the cache writes through, nearly every line is equal to the memory, and only its tag is kept here. A line gets
//! data of its own when something else changes the memory under it, or in write-back mode.
//!
//! Seen with cache.s: no write-allocate; 0x20000000 + address is another line than the same address from 0; code and
//! data share the lines. Seen with replace.s: an invalid way is filled first, the fetches of the two instructions ahead
//! bring lines in; a read, a write or a fetch that hits is a use of the way, the line fill of a read or of one word fetched
//! ahead is not. Inferred from both and from invalidate.s: a line fill replaces the way after the one last used in the set;
//! that for a branch to the last word of a line is a use (docs/hardware/soc/clocks-power.md).
//!
//! Seen with cache.s: once a way is invalidated, its tags hold a page of the program, wherever the code that reads them
//! is; inferred: that of the code that gave the command.
//!
//! Not modelled: the counters of accesses and hits, which would need work at each instruction; the write buffer, which
//! costs time only after some 11 writes in a row.
//!
//! Seen with modes.s: the flash at 0x30000000 is cached; the lockdown command does a line fill, and the invalidate
//! command on a range takes the locked line too; in write-back mode a write that misses goes to the memory.
//!
//! GUESSES: the commands on a line leave the same in the tags, and take locked lines, as those on a way and a range; of
//! several invalid ways the lowest is filled; all addresses below 0x80000000 are cached.
use std::collections::BTreeMap;

pub const SETS: usize = 256;
pub const WAYS: usize = 4;
pub const LINE: usize = 16;
/// Bits 29:12 of the address, the tag, and 11:4, the set
const ADDRESS: u32 = 0x3fff_fff0;

// Flags in the low bits of an entry of `lines`, below the line's address. An invalid entry has an address too, for `tag`.
const VALID: u32 = 1;
/// The line's contents are in `data`; otherwise they are those of the SDRAM
const OWN: u32 = 2;
const LOCKED: u32 = 4;
/// Written in write-back mode, and not yet in the memory
const DIRTY: u32 = 8;

/// No line has this address
const NONE: u32 = 1;

// Bits of R_CACHE_CTRL
const ON: u32 = 1;
const WRITE_BACK: u32 = 4;
/// Bit of R_CACHE_CFG that opens the tags
const TAGS_OPEN: u32 = 4;
// Bits of the commands
const GO: u32 = 1 << 31;
const INVALIDATE: u32 = 1;
const DRAIN: u32 = 2;

pub struct Cache {
    /// For each set, the address of the line last used, if it can be read in the SDRAM without a search, or `NONE`
    hint: [u32; SETS],
    /// Way w of set s at 4 * s + w
    lines: [u32; SETS * WAYS],
    data: Vec<[u8; LINE]>,
    /// The way last used in each set: a line fill replaces the one after it, if all are valid
    last: [u8; SETS],
    ctrl: u32,
    config: u32,
    range_size: u32,
    valid: usize,
    /// Lines with data of their own
    own: usize,
    /// Lines of the SDRAM's address 0x20000000: the same memory may then be in the cache twice
    high: usize,
    /// A write to a hinted line needs a search all the same
    search_writes: bool,
    /// Reads that gave stale contents: for each program counter, how many, and the last address
    pub stale: BTreeMap<u32, (u64, u32)>,
}

impl Default for Cache {
    fn default() -> Self {
        Cache {
            hint: [NONE; SETS],
            lines: [0; SETS * WAYS],
            data: vec![[0; LINE]; SETS * WAYS],
            last: [0; SETS],
            ctrl: 0,
            config: 0,
            range_size: 0,
            valid: 0,
            own: 0,
            high: 0,
            search_writes: false,
            stale: BTreeMap::new(),
        }
    }
}

#[inline(always)]
fn set_of(a: u32) -> usize {
    a as usize / LINE % SETS
}

/// Where the line is in the SDRAM; `None` for other memories. What is cached at address 0 is the SDRAM: the cache is
/// off as long as the BootROM is there.
fn in_sdram(line: u32, size: usize) -> Option<usize> {
    let o = (line & 0xff_fff0) as usize;
    (matches!(line >> 24, 0 | 0x20) && o < size).then_some(o)
}

impl Cache {
    #[inline(always)]
    pub fn caches(&self, a: u32) -> bool {
        self.ctrl & ON != 0 && a < 0x8000_0000
    }
    /// The address can be read in the SDRAM, as the cache has the same there.
    #[inline(always)]
    pub fn reads_through(&self, a: u32) -> bool {
        self.hint[set_of(a)] == a & !15
    }
    /// The address can be written in the SDRAM, and nothing else has to be done.
    #[inline(always)]
    pub fn writes_through(&self, a: u32) -> bool {
        self.reads_through(a) && !self.search_writes
    }
    /// Nothing is in the cache. A write brings nothing in.
    pub fn idle(&self) -> bool {
        self.valid == 0
    }

    /// The only place where a line changes
    fn change(&mut self, i: usize, line: u32) {
        let old = std::mem::replace(&mut self.lines[i], line);
        let is = |l: u32, flag: u32| (l & flag != 0) as usize;
        let high = |l: u32| (l & VALID != 0 && l >> 24 == 0x20) as usize;
        self.valid = self.valid + is(line, VALID) - is(old, VALID);
        self.own = self.own + is(line, OWN) - is(old, OWN);
        self.high = self.high + high(line) - high(old);
        self.hint[i / WAYS] = NONE;
        self.update();
    }
    fn update(&mut self) {
        self.search_writes = self.high != 0 || self.ctrl & WRITE_BACK != 0;
    }

    fn find(&self, a: u32) -> Option<usize> {
        let first = set_of(a) * WAYS;
        (first..first + WAYS)
            .find(|i| self.lines[*i] & VALID != 0 && self.lines[*i] & ADDRESS == a & ADDRESS)
    }

    /// The CPU has used line `i`.
    fn touch(&mut self, i: usize) {
        let l = self.lines[i];
        self.last[i / WAYS] = (i % WAYS) as u8;
        self.hint[i / WAYS] = if l & OWN == 0 { l & ADDRESS } else { NONE };
    }
    /// The CPU fetches at `a`: a use of the line, if it is there. False if it misses.
    pub fn hit(&mut self, a: u32) -> bool {
        self.find(a).map(|i| self.touch(i)).is_some()
    }

    /// Gives a line data of its own, from the SDRAM as it is now.
    fn separate(&mut self, i: usize, sdram: &[u8]) {
        let l = self.lines[i];
        if l & VALID != 0 && l & OWN == 0 {
            let o = (l & 0xff_fff0) as usize;
            self.data[i].copy_from_slice(&sdram[o..o + LINE]);
            self.change(i, l | OWN);
        }
    }

    /// To be called before `len` bytes at `at` in the SDRAM are changed by anything but the CPU through the cache.
    pub fn overwritten(&mut self, at: usize, len: usize, sdram: &[u8]) {
        if self.valid == 0 || len == 0 {
            return;
        }
        let (first, last) = (at / LINE, (at + len - 1) / LINE);
        let hit = |l: u32| {
            l & VALID != 0
                && in_sdram(l & ADDRESS, sdram.len())
                    .is_some_and(|o| (first..=last).contains(&(o / LINE)))
        };
        if last - first < SETS {
            for n in first..=last {
                let s = n % SETS * WAYS;
                for i in s..s + WAYS {
                    if hit(self.lines[i]) {
                        self.separate(i, sdram);
                    }
                }
            }
        } else {
            for i in 0..SETS * WAYS {
                if hit(self.lines[i]) {
                    self.separate(i, sdram);
                }
            }
        }
    }

    /// Changes the lines that have data of their own as the SDRAM was: for changes that come from outside the camera.
    pub fn poked(&mut self, at: usize, d: &[u8]) {
        if self.own == 0 {
            return;
        }
        for (l, line) in self.lines.iter().zip(&mut self.data) {
            let Some(o) = in_sdram(l & ADDRESS, usize::MAX) else {
                continue;
            };
            if l & OWN != 0 && o < at + d.len() && at < o + LINE {
                for (k, b) in line.iter_mut().enumerate() {
                    if (at..at + d.len()).contains(&(o + k)) {
                        *b = d[o + k - at];
                    }
                }
            }
        }
    }

    /// Writes a line of the write-back mode to the memory.
    fn drain(&mut self, i: usize, sdram: &mut [u8]) {
        let l = self.lines[i];
        if l & DIRTY == 0 {
            return;
        }
        if let Some(o) = in_sdram(l & ADDRESS, sdram.len()) {
            self.overwritten(o, LINE, sdram); // the same memory at its other address
            sdram[o..o + LINE].copy_from_slice(&self.data[i]);
            self.change(i, l & !(DIRTY | OWN));
        }
    }

    /// Reads `n` bytes of a line that is in the cache.
    pub fn read(&mut self, a: u32, n: usize, pc: u32, sdram: &[u8]) -> Option<u32> {
        let i = self.find(a)?;
        self.touch(i);
        self.value(i, a, n, pc, sdram)
    }
    /// The same when it is not a use, or has been counted as one
    pub fn present(&mut self, a: u32, n: usize, pc: u32, sdram: &[u8]) -> Option<u32> {
        self.value(self.find(a)?, a, n, pc, sdram)
    }
    fn value(&mut self, i: usize, a: u32, n: usize, pc: u32, sdram: &[u8]) -> Option<u32> {
        let l = self.lines[i];
        let at = a as usize % LINE;
        let o = in_sdram(l & ADDRESS, sdram.len());
        let word = |d: &[u8]| {
            let mut w = [0; 4];
            w[..n].copy_from_slice(&d[at..at + n]);
            u32::from_le_bytes(w)
        };
        if l & OWN == 0 {
            return Some(word(&sdram[o?..]));
        }
        let v = word(&self.data[i]);
        if l & DIRTY == 0 && o.is_some_and(|o| word(&sdram[o..]) != v) {
            let s = self.stale.entry(pc).or_default();
            *s = (s.0 + 1, a);
        }
        Some(v)
    }

    /// Line fill: brings in the line of `a`, whose contents are `d`. False if all four ways are locked.
    pub fn fill(&mut self, a: u32, d: &[u8], sdram: &mut [u8]) -> bool {
        let s = set_of(a);
        let free = (0..WAYS).find(|w| self.lines[s * WAYS + w] & VALID == 0);
        let turn = (0..WAYS)
            .map(|k| (self.last[s] as usize + 1 + k) % WAYS)
            .find(|w| self.lines[s * WAYS + w] & LOCKED == 0);
        let Some(w) = free.or(turn) else {
            return false;
        };
        self.drain(s * WAYS + w, sdram);
        self.put(s * WAYS + w, a, d, sdram.len());
        true
    }
    fn put(&mut self, i: usize, a: u32, d: &[u8], size: usize) {
        let l = a & ADDRESS | VALID;
        if in_sdram(a & ADDRESS, size).is_some() {
            self.change(i, l);
        } else {
            self.data[i].copy_from_slice(&d[..LINE]);
            self.change(i, l | OWN);
        }
    }

    /// The CPU writes at `a`, which is `o` in the SDRAM. True if the write stays in the cache; otherwise the caller
    /// writes the memory.
    pub fn write(&mut self, a: u32, o: usize, d: &[u8], sdram: &mut [u8]) -> bool {
        let caches = self.caches(a);
        let back = caches && self.ctrl & WRITE_BACK != 0;
        let mut here = None;
        let first = set_of(a) * WAYS;
        for i in first..first + WAYS {
            let l = self.lines[i];
            if l & VALID == 0 || in_sdram(l & ADDRESS, sdram.len()) != Some(o & !15) {
                continue;
            }
            if caches && l & ADDRESS == a & ADDRESS {
                here = Some(i);
            } else if !back {
                self.separate(i, sdram);
            }
        }
        let Some(i) = here else {
            if back {
                self.overwritten(o, d.len(), sdram);
            }
            return false;
        };
        if back {
            self.separate(i, sdram);
            self.change(i, self.lines[i] | DIRTY);
        }
        if self.lines[i] & OWN != 0 {
            self.data[i][a as usize % LINE..][..d.len()].copy_from_slice(d);
        }
        self.touch(i);
        back
    }

    /// A register, or `None` if it has no model: bus accesses and hits are counted at +0x40 and +0x44 in the Generalplus SDK.
    pub fn register(&self, o: u32) -> Option<u32> {
        match o {
            0 => Some(self.ctrl),
            4 => Some(self.config),
            _ => None,
        }
    }

    /// The lockdown command needs the line's contents: it is given back for `lock`.
    /// `pc` is where the instruction is that gives the command.
    pub fn command(&mut self, o: u32, v: u32, pc: u32, sdram: &mut [u8]) -> Command {
        let way = v as usize >> 2 & 3;
        let go = v & GO != 0;
        match o {
            0 => {
                self.ctrl = v;
                self.hint = [NONE; SETS];
                self.update();
            }
            4 => self.config = v,
            8 if go => self.act(set_of(v) * WAYS + way, v, pc, sdram),
            0xc if go => return Command::Lock(v & ADDRESS),
            0x10 => {} // the write buffer: not modelled
            0x14 if go => self.act(set_of(v) * WAYS + way, DRAIN, pc, sdram), // Generalplus SDK only
            0x18 if go => {
                for s in 0..SETS {
                    self.act(s * WAYS + way, v, pc, sdram);
                }
            }
            0x1c => self.range_size = v,
            0x20 if go => {
                let from = v & ADDRESS;
                for i in 0..SETS * WAYS {
                    let l = self.lines[i];
                    let into = (l & ADDRESS).checked_sub(from);
                    if l & VALID != 0 && into.is_some_and(|d| d < self.range_size) {
                        self.act(i, v, pc, sdram);
                    }
                }
            }
            8 | 0xc | 0x14 | 0x18 | 0x20 => {}
            _ => return Command::Unknown,
        }
        Command::Done
    }
    fn act(&mut self, i: usize, v: u32, pc: u32, sdram: &mut [u8]) {
        if v & DRAIN != 0 {
            self.drain(i, sdram);
        }
        if v & INVALIDATE != 0 {
            self.change(i, pc & ADDRESS & !0xfff);
        }
    }
    pub fn lock(&mut self, a: u32, way: usize, d: &[u8], sdram: &mut [u8]) {
        let i = set_of(a) * WAYS + way;
        self.drain(i, sdram);
        self.put(i, a, d, sdram.len());
        self.change(i, self.lines[i] | LOCKED);
    }

    /// What the CPU reads at 0xF7000000 + `o`, if the tags are open: 17:0 bits 29:12 of the address, 18 locked, 19 valid
    pub fn tag(&self, o: u32) -> Option<u32> {
        let way = (o >> 20) as usize;
        if self.config & TAGS_OPEN == 0 || way >= WAYS || o & 0xf_f000 != 0 {
            return None;
        }
        let l = self.lines[set_of(o) * WAYS + way];
        let flag = |f: u32, bit: u32| ((l & f != 0) as u32) << bit;
        Some((l & ADDRESS) >> 12 | flag(LOCKED, 18) | flag(VALID, 19))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Done,
    /// Bring in the line at this address, and keep it
    Lock(u32),
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::{LINE, SETS, WAYS};
    use crate::bus::Bus;
    use crate::cpu::Memory;
    use crate::image::{FLASH_SIZE, ROM_SIZE};

    const CTRL: u32 = 0xff00_0000;
    const DRAIN: u32 = 0x8000_0002;
    const INVALIDATE: u32 = 0x8000_0001;
    const UNCACHED: u32 = 0xa000_0000;
    const WAY: u32 = 0x1000;
    const A: u32 = 0x1_2340;

    fn bus(ctrl: u32) -> Bus {
        let mut b = Bus::new(vec![0; ROM_SIZE], vec![0x5a; FLASH_SIZE]);
        b.sdram_at_0 = true;
        b.write32(CTRL, ctrl);
        b
    }
    fn master(b: &mut Bus, v: u32) {
        b.master_write(0x2000_0000 | A, &v.to_le_bytes());
    }

    #[test]
    fn stale_until_invalidated() {
        for way in 0..5 {
            let mut b = bus(3);
            b.write32(A, 1);
            assert_eq!((b.read32(A), b.read32(UNCACHED | A)), (1, 1));
            master(&mut b, 2);
            assert_eq!((b.read32(A), b.read8(A + 4)), (1, 0));
            assert_eq!(b.read32(UNCACHED | A), 2);
            assert_eq!(b.cache.stale.values().next(), Some(&(1, A)));
            match way {
                0 => (0..4).for_each(|w| b.write32(CTRL + 8, INVALIDATE | A & 0xff0 | w << 2)),
                1 => (0..4).for_each(|w| b.write32(CTRL + 0x18, INVALIDATE | w << 2)),
                2 => {
                    b.write32(CTRL + 0x1c, 16);
                    b.write32(CTRL + 0x20, INVALIDATE | A);
                }
                // Other lines take its place
                3 => (1..5).for_each(|k| {
                    b.read32(A + k * WAY);
                    b.read32(A + k * WAY);
                }),
                _ => b.write32(CTRL, 0),
            }
            assert_eq!(b.read32(A), 2);
        }
    }

    #[test]
    fn commands_for_others_leave_it() {
        let mut b = bus(3);
        b.read32(A);
        master(&mut b, 2);
        b.write32(CTRL + 0x1c, 0x100);
        for v in [
            INVALIDATE | (A + 16),
            INVALIDATE | (A - 0x100),
            INVALIDATE | 0x2000_0000 | A,
            A | 1,
        ] {
            b.write32(CTRL + 0x20, v);
        }
        b.write32(CTRL + 8, INVALIDATE | (A + 16) & 0xff0);
        b.write32(CTRL + 0x10, 1);
        assert_eq!(b.read32(A), 0);
    }

    /// The image converter is another bus master: its result is stale through the cache, and right without it.
    #[test]
    fn stale_after_the_converter() {
        const CONV: u32 = 0xc024_0000;
        const FROM: u32 = 0x4_0000;
        let mut b = bus(3);
        b.write32(FROM, 0x0002_0001);
        b.write32(A, 0x0009_0009);
        b.read32(A);
        // Two pixels, exchanged by half a turn
        for (o, v) in [
            (0, 0x2000_0000 | FROM),
            (4, 0x2000_0000 | A),
            (8, 2),
            (0xc, 1),
            (0x10, 0x1_2801),
            (0x14, 1),
        ] {
            b.write32(CONV + o, v);
        }
        b.tick(1000);
        assert_eq!(b.read32(CONV + 0x18) & 1, 1);
        assert_eq!(b.read32(A), 0x0009_0009);
        assert_eq!(b.read32(UNCACHED | A), 0x0001_0002);
        b.write32(CTRL + 0x1c, 16);
        b.write32(CTRL + 0x20, INVALIDATE | A);
        assert_eq!(b.read32(A), 0x0001_0002);
    }

    /// What the test or the page writes is seen at once.
    #[test]
    fn poke_is_seen() {
        let mut b = bus(3);
        b.read32(A);
        master(&mut b, 2);
        b.poke(A + 1, &[7]);
        assert_eq!((b.read32(A), b.peek32(A)), (0x700, 0x702));
    }

    #[test]
    fn write_back() {
        let mut b = bus(7);
        // A write that misses goes to the memory, and brings nothing in
        b.write32(A, 9);
        assert_eq!(b.read32(UNCACHED | A), 9);
        b.write32(UNCACHED | A, 0);
        assert_eq!(b.read32(A), 0);
        b.write32(A, 1);
        assert_eq!((b.read32(A), b.read32(UNCACHED | A)), (1, 0));
        b.write32(CTRL + 0x1c, 16);
        b.write32(CTRL + 0x20, DRAIN | A);
        assert_eq!(b.read32(UNCACHED | A), 1);
        // Invalidated before it was drained: lost
        b.write32(A, 2);
        b.write32(CTRL + 0x20, INVALIDATE | A);
        assert_eq!(b.read32(A), 1);
        // Written when others take its place
        b.write32(A, 3);
        (1..5).for_each(|k| {
            b.read32(A + k * WAY);
            b.read32(A + k * WAY);
        });
        assert_eq!(b.read32(UNCACHED | A), 3);
        assert!(b.cache.stale.is_empty());
    }

    /// As the stock firmware's routine at 0x17DB8 does it
    #[test]
    fn lockdown_and_tags() {
        let mut b = bus(3);
        let tag = 0xf700_0000 | A & 0xff0;
        assert_eq!(b.read32(tag), 0);
        b.write32(CTRL + 4, 4);
        b.write32(CTRL + 0xc, 0x8000_0000 | A | 2 << 2);
        assert_eq!(b.read32(tag + (2 << 20)), A >> 12 | 3 << 18);
        assert_eq!(b.read32(tag), 0);
        master(&mut b, 2);
        (2..40).for_each(|k| _ = b.read32(A + k / 2 * WAY)); // each twice, to go through the ways
        assert_eq!(b.read32(A), 0);
        // With all four ways locked, the others are read without the cache
        for w in 0..4 {
            b.write32(CTRL + 0xc, 0x8000_0000 | (A + w * WAY) | w << 2);
        }
        b.write32(UNCACHED | (A + 9 * WAY), 5);
        assert_eq!(b.read32(A + 9 * WAY), 5);
        b.write32(UNCACHED | (A + 9 * WAY), 6);
        assert_eq!(b.read32(A + 9 * WAY), 6);
    }

    /// As cache.s, replace.s and invalidate.s found on the camera
    #[test]
    fn the_way_after_the_last_used() {
        let line = |k: u32| A + k * WAY;
        // The last use of the first line: a read, a write; or of the third, a fetch ahead that hits
        for (how, gone) in [(0, 1), (1, 1), (2, 3)] {
            let mut b = bus(3);
            (0..4).for_each(|k| _ = b.read32(line(k)));
            match how {
                0 => _ = b.read32(line(0)),
                1 => b.write32(line(0), 0),
                _ => _ = b.fetch32(line(2) - 8),
            }
            b.read32(line(4));
            for k in 0..5 {
                let there = b.cache.find(line(k)).is_some();
                assert_eq!(there, k != gone, "{how}: line {k}");
            }
            // The line fill of a read or of a fetch is no use of the way; the fetch of a second word is
            for (words, gone) in [(0, 4), (1, 5), (0, 6), (2, 5), (0, (gone + 1) % 4)] {
                match words {
                    0 => _ = b.read32(line(5)),
                    n => _ = b.fetch32(line(6) - 12 + 4 * n),
                }
                assert!(b.cache.find(line(gone)).is_none(), "{how}: line {gone}");
            }
        }
    }

    #[test]
    fn flash_window() {
        let mut b = bus(3);
        assert_eq!(b.read32(0x3000_1000), 0x5a5a_5a5a);
        b.per.flash.data[0x1000] = 0;
        assert_eq!(b.read32(0x3000_1000), 0x5a5a_5a5a);
        assert_eq!(b.read32(0xb000_1000), 0x5a5a_5a00);
    }

    /// The same rules, with the data in every line and no short cut
    #[derive(Default, Clone)]
    struct Plain {
        lines: Vec<Option<(u32, [u8; LINE], bool)>>,
        last: Vec<usize>,
        ctrl: u32,
    }
    impl Plain {
        fn find(&self, a: u32) -> Option<usize> {
            let s = (a as usize >> 4) % SETS * WAYS;
            (s..s + WAYS).find(|i| self.lines[*i].is_some_and(|l| l.0 == a & !15))
        }
        fn drain(&mut self, i: usize, m: &mut [u8]) {
            if let Some((a, d, dirty @ true)) = &mut self.lines[i] {
                let o = *a as usize & 0x7f_fff0;
                m[o..o + LINE].copy_from_slice(d);
                *dirty = false;
            }
        }
        fn line(&mut self, a: u32, m: &mut [u8]) -> usize {
            let s = (a as usize >> 4) % SETS;
            if let Some(i) = self.find(a) {
                self.last[s] = i % WAYS;
                return i;
            }
            let free = (0..WAYS).find(|w| self.lines[s * WAYS + w].is_none());
            let w = free.unwrap_or((self.last[s] + 1) % WAYS);
            let i = s * WAYS + w;
            self.drain(i, m);
            let o = a as usize & 0x7f_fff0;
            self.lines[i] = Some((a & !15, m[o..o + LINE].try_into().unwrap(), false));
            i
        }
        fn read(&mut self, a: u32, m: &mut [u8]) -> u32 {
            let o = a as usize & 0x7f_fffc;
            if a >> 31 != 0 || self.ctrl & 1 == 0 {
                return u32::from_le_bytes(m[o..o + 4].try_into().unwrap());
            }
            let i = self.line(a, m);
            let d = self.lines[i].unwrap().1;
            u32::from_le_bytes(d[o % LINE..][..4].try_into().unwrap())
        }
        fn write(&mut self, a: u32, v: u32, m: &mut [u8]) {
            let (o, v) = (a as usize & 0x7f_fffc, v.to_le_bytes());
            let cached = a >> 31 == 0 && self.ctrl & 1 != 0;
            let back = cached && self.ctrl & 4 != 0;
            let i = self.find(a).filter(|_| cached);
            if let Some(i) = i {
                self.last[i / WAYS] = i % WAYS;
            }
            if let Some((_, d, dirty)) = i.and_then(|i| self.lines[i].as_mut()) {
                d[o % LINE..][..4].copy_from_slice(&v);
                *dirty |= back;
            }
            if !back || i.is_none() {
                m[o..o + 4].copy_from_slice(&v);
            }
        }
        fn act(&mut self, i: usize, v: u32, m: &mut [u8]) {
            if v & 2 != 0 {
                self.drain(i, m);
            }
            if v & 1 != 0 {
                self.lines[i] = None;
            }
        }
    }

    #[test]
    fn like_a_plain_cache() {
        let mut b = bus(3);
        let mut m = b.sdram.to_vec();
        let mut p = Plain {
            lines: vec![None; SETS * WAYS],
            last: vec![0; SETS],
            ctrl: 3,
        };
        let mut seed = 1u64;
        let mut random = |n: u32| {
            seed = seed.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
            (seed >> 33) as u32 % n
        };
        for n in 0..400_000u32 {
            // Seven lines of the same place in four sets, at three addresses
            let at = random(7) * WAY + random(4) * 0x10 + random(4) * 4;
            let a = at | [0, 0, 0x2000_0000, UNCACHED][random(4) as usize];
            match random(100) {
                0..50 => assert_eq!(b.read32(a), p.read(a, &mut m), "read {n} of 0x{a:x}"),
                50..85 => {
                    b.write32(a, n);
                    p.write(a, n, &mut m);
                }
                85..94 => {
                    let d = vec![n as u8; random(0x3000) as usize];
                    b.master_write(at, &d);
                    m[at as usize..][..d.len()].copy_from_slice(&d);
                }
                94..98 => {
                    let v = random(4);
                    let size = random(16) * 16;
                    b.write32(CTRL + 0x1c, size);
                    b.write32(CTRL + 0x20, 0x8000_0000 | a & 0x3fff_fff0 | v);
                    for i in 0..SETS * WAYS {
                        let from = a & 0x3fff_fff0;
                        if p.lines[i].is_some_and(|l| (from..from + size).contains(&l.0)) {
                            p.act(i, v, &mut m);
                        }
                    }
                }
                98 => {
                    let v = 0x8000_0000 | random(16);
                    b.write32(CTRL + 0x18, v);
                    for s in 0..SETS {
                        p.act(s * WAYS + (v as usize >> 2 & 3), v, &mut m);
                    }
                }
                _ => {
                    p.ctrl = [3, 3, 7, 0][random(4) as usize];
                    b.write32(CTRL, p.ctrl);
                }
            }
        }
        assert!(b.sdram[..] == m[..]);
        assert!(!b.cache.stale.is_empty());
    }
}
