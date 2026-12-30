use super::*;
use alloc::vec::Vec;

/// The flash as a chip holds it. The power fails in the middle of operation `cut`, counted from 0.
pub struct Chip {
    pub data: Vec<u8>,
    pub running: Option<Vec<u8>>,
    pub operations: usize,
    pub cut: Option<usize>,
}
impl Chip {
    pub fn blank() -> Chip {
        Chip {
            data: vec![0xFF; 0x80_0000],
            running: None,
            operations: 0,
            cut: None,
        }
    }
    /// Header and first stage, as far as [`is_ours`] looks at them
    pub fn lay_out(&mut self) {
        let source = 0x307F_C000u32.to_le_bytes();
        self.data[..4].copy_from_slice(b"SPII");
        self.data[4..8].copy_from_slice(&source);
        for i in 0..4 {
            self.data[20 + i] = source[i] ^ b"SPII"[i];
        }
        self.data[0x7F_C800..][..15].copy_from_slice(b"H92 first stage");
    }
    pub fn put(&mut self, slot: Part, number: u32, program: &[u8]) {
        let r = record(number, slot, &header(program));
        let d = &mut self.data[slot.range()];
        d.fill(0xFF);
        d[..RECORD].copy_from_slice(&r);
        d[PROGRAM..][..program.len()].copy_from_slice(program);
    }
    /// How much of the next operation is done
    fn share(&mut self, all: usize) -> (usize, Result<(), Broken>) {
        let now = self.operations;
        self.operations += 1;
        match self.cut {
            Some(cut) if now == cut => (all / 2, Err(Broken)),
            Some(cut) if now > cut => (0, Err(Broken)),
            _ => (all, Ok(())),
        }
    }
    /// What the first stage would start (`../../../boot`)
    pub fn starts(&self) -> Option<&[u8]> {
        let crc = |s: Part| word(&self.data, s.range().start + 16);
        let good = Part::SLOTS.map(|s| program(&self.data, s).filter(|(_, d)| Crc::of(d) == crc(s)));
        good.into_iter().flatten().max_by_key(|p| p.0).map(|p| p.1)
    }
}
impl Flash for Chip {
    fn contents(&self) -> &[u8] {
        &self.data
    }
    fn running(&self) -> Option<&[u8]> {
        self.running.as_deref()
    }
    fn erase(&mut self, part: Part, at: usize) -> Result<(), Broken> {
        assert!(at.is_multiple_of(SECTOR) && at < part.range().len());
        let (n, done) = self.share(SECTOR);
        self.data[part.range()][at..at + n].fill(0xFF);
        done
    }
    fn program(&mut self, part: Part, at: usize, data: &[u8]) -> Result<(), Broken> {
        let (n, done) = self.share(data.len());
        let to = &mut self.data[part.range()][at..at + data.len()];
        assert!(to.iter().all(|b| *b == 0xFF), "not blank");
        to[..n].copy_from_slice(&data[..n]);
        done
    }
}

fn header(program: &[u8]) -> Header {
    Header {
        version: *b"0.2.0\0\0\0\0\0\0\0\0\0\0\0",
        length: program.len(),
        crc: Crc::of(program),
    }
}
/// Repairs the checksum of a header that was changed
pub fn seal(file: &mut [u8]) {
    let crc = Crc::of(&file[..HEADER - 4]);
    file[HEADER - 4..HEADER].copy_from_slice(&crc.to_le_bytes());
}
/// As `image.py update` makes it
pub fn file(program: &[u8]) -> Vec<u8> {
    let h = header(program);
    let mut f = b"H92U\x01\0\0\0H92\0\0\0\0\0".to_vec();
    f.extend(h.version);
    f.extend((h.length as u32).to_le_bytes());
    f.extend(h.crc.to_le_bytes());
    f.resize(HEADER, 0);
    seal(&mut f);
    f.extend(program);
    f
}
/// Some program: its size is no multiple of a sector
pub fn some(seed: u8) -> Vec<u8> {
    (0..3 * SECTOR + 1236).map(|i| (i * 7 + i / 256) as u8 ^ seed).collect()
}
fn read(f: &[u8]) -> Result<Header, Refusal> {
    Header::read(f.first_chunk().unwrap(), f.len() as u64)
}

#[test]
fn checksum() {
    assert_eq!(Crc::of(b"123456789"), 0xCBF4_3926);
}

#[test]
fn files() {
    let good = file(&some(0));
    let h = read(&good).unwrap();
    assert_eq!((h.version(), h.length()), ("0.2.0", some(0).len()));
    let changed = |at: usize, value: u8| {
        let mut f = good.clone();
        f[at] = value;
        f
    };
    for at in 4..HEADER {
        assert_eq!(read(&changed(at, 0x5A)), Err(Refusal::Damaged), "{at}");
    }
    // Something else, another format, another camera
    for (at, value) in [(0, b'X'), (4, 2), (8, b'K')] {
        let mut f = changed(at, value);
        seal(&mut f);
        assert_eq!(read(&f), Err(Refusal::Foreign));
    }
    // Cut short, or longer than it says
    assert_eq!(read(&good[..good.len() - 1]), Err(Refusal::Damaged));
    assert_eq!(read(&[good.clone(), vec![0]].concat()), Err(Refusal::Damaged));
    // Too large for a slot, empty, no whole words
    for length in [SLOT_SIZE - PROGRAM + 4, 0, 6] {
        let mut f = good.clone();
        f[32..36].copy_from_slice(&(length as u32).to_le_bytes());
        seal(&mut f);
        let h = Header::read(f.first_chunk().unwrap(), (HEADER + length) as u64);
        assert_eq!(h, Err(Refusal::Damaged));
    }
}

#[test]
fn the_slot_that_does_not_run() {
    use Part::{First, Second};
    let (a, b) = (some(1), some(2));
    let with = |first: Option<u32>, second: Option<(u32, &[u8])>, running: Option<&[u8]>| {
        let mut c = Chip::blank();
        c.lay_out();
        if let Some(n) = first {
            c.put(First, n, &a);
        }
        if let Some((n, d)) = second {
            c.put(Second, n, d);
        }
        // What changes itself is not compared
        c.running = running.map(|r| r[..SECTOR].to_vec());
        place(&c)
    };
    assert_eq!(with(Some(2), Some((1, &a)), Some(&a)), Some((Second, 3)));
    assert_eq!(with(Some(2), Some((5, &a)), Some(&a)), Some((First, 6)));
    assert_eq!(with(Some(2), None, Some(&a)), Some((Second, 3)));
    assert_eq!(with(Some(2), Some((3, &b)), Some(&b)), Some((First, 4)));
    // The older one runs, by the key: the newer one does not work, and goes
    assert_eq!(with(Some(2), Some((3, &b)), Some(&a)), Some((Second, 4)));
    // Not from the flash, or from another one
    assert_eq!(with(Some(2), Some((3, &b)), None), None);
    assert_eq!(with(Some(2), None, Some(&b)), None);
    assert_eq!(with(None, None, Some(&a)), None);
    assert_eq!(with(Some(u32::MAX), None, Some(&a)), None);
}
