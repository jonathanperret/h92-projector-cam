//! 128 KiB of RAM at address 0, for tests of the core alone.
#![allow(dead_code)]
use h92emu::cpu::Memory;
use std::collections::BTreeMap;

pub struct Ram {
    pub b: Vec<u8>,
    /// Bytes written by the core
    pub wrote: BTreeMap<u32, u8>,
}

impl Ram {
    pub fn new() -> Self {
        Ram {
            b: vec![0; 0x20000],
            wrote: BTreeMap::new(),
        }
    }
    pub fn put32(&mut self, a: u32, v: u32) {
        self.b[a as usize..a as usize + 4].copy_from_slice(&v.to_le_bytes());
    }
    pub fn put16(&mut self, a: u32, v: u16) {
        self.b[a as usize..a as usize + 2].copy_from_slice(&v.to_le_bytes());
    }
    pub fn get32(&self, a: u32) -> u32 {
        u32::from_le_bytes(self.b[a as usize..a as usize + 4].try_into().unwrap())
    }
    fn read(&self, a: u32, n: u32) -> u32 {
        assert!(
            a.is_multiple_of(n),
            "the core must align its accesses: {a:x}"
        );
        (0..n).fold(0, |v, i| {
            v | (*self.b.get((a.wrapping_add(i)) as usize).unwrap_or(&0) as u32) << (8 * i)
        })
    }
    fn write(&mut self, a: u32, n: u32, v: u32) {
        assert!(
            a.is_multiple_of(n),
            "the core must align its accesses: {a:x}"
        );
        for i in 0..n {
            let b = (v >> (8 * i)) as u8;
            self.wrote.insert(a + i, b);
            if let Some(x) = self.b.get_mut((a + i) as usize) {
                *x = b
            }
        }
    }
}

impl Memory for Ram {
    fn fetch32(&mut self, a: u32) -> u32 {
        self.read(a, 4)
    }
    fn fetch16(&mut self, a: u32) -> u16 {
        self.read(a, 2) as u16
    }
    fn read8(&mut self, a: u32) -> u8 {
        self.read(a, 1) as u8
    }
    fn read16(&mut self, a: u32) -> u16 {
        self.read(a, 2) as u16
    }
    fn read32(&mut self, a: u32) -> u32 {
        self.read(a, 4)
    }
    fn write8(&mut self, a: u32, v: u8) {
        self.write(a, 1, v as u32)
    }
    fn write16(&mut self, a: u32, v: u16) {
        self.write(a, 2, v as u32)
    }
    fn write32(&mut self, a: u32, v: u32) {
        self.write(a, 4, v)
    }
}
