//! A flash for tests.
use crate::*;
use alloc::vec;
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
    /// The rescue program, as `image.py` puts it there
    pub fn put_rescue(&mut self, program: &[u8]) {
        let mut r = b"H92R\0\0\0\0".to_vec();
        r.extend(((RESCUE.start + PROGRAM) as u32).to_le_bytes());
        r.extend((program.len() as u32).to_le_bytes());
        r.extend(Crc::of(program).to_le_bytes());
        r.extend(Crc::of(&r).to_le_bytes());
        let d = &mut self.data[RESCUE];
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
