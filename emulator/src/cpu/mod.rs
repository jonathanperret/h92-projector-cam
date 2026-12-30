//! ARM7TDMI interpreter (ARMv4T, no coprocessor). See the README for why this core.
//!
//! It is not cycle-accurate: `Cpu::steps` counts instructions, not clock cycles.

mod arm;
mod thumb;

/// What the core needs from the rest of the machine. Addresses are passed as the core drives them:
/// halfword and word accesses are already aligned down, the rotation of an unaligned load is done by the core.
pub trait Memory {
    fn fetch32(&mut self, a: u32) -> u32;
    fn fetch16(&mut self, a: u32) -> u16;
    fn read8(&mut self, a: u32) -> u8;
    fn read16(&mut self, a: u32) -> u16;
    fn read32(&mut self, a: u32) -> u32;
    fn write8(&mut self, a: u32, v: u8);
    fn write16(&mut self, a: u32, v: u16);
    fn write32(&mut self, a: u32, v: u32);
}

pub const N: u32 = 1 << 31;
pub const Z: u32 = 1 << 30;
pub const C: u32 = 1 << 29;
pub const V: u32 = 1 << 28;
pub const I: u32 = 1 << 7;
pub const F: u32 = 1 << 6;
pub const T: u32 = 1 << 5;

/// Bits that exist in the status registers of ARMv4T; the others read as 0.
const PSR_BITS: u32 = 0xf000_00ff;

pub const USR: u32 = 0x10;
pub const FIQ: u32 = 0x11;
pub const IRQ: u32 = 0x12;
pub const SVC: u32 = 0x13;
pub const ABT: u32 = 0x17;
pub const UND: u32 = 0x1b;
pub const SYS: u32 = 0x1f;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    None,
    /// SVC (SWI) taken; the comment field.
    Swi(u32),
    /// The instruction is not defined in ARMv4T; the undefined-instruction exception was taken.
    Undefined(u32),
    /// The architecture leaves the result open; what we did may differ from the real core.
    Unpredictable(u32),
}

#[derive(Clone)]
pub struct Cpu {
    /// r0-r14 of the current mode. r[15] is the address of the instruction being executed, or of the next one
    /// between two steps.
    r: [u32; 16],
    cpsr: u32,
    /// r13, r14, spsr per bank: usr/sys, fiq, irq, svc, abt, und
    bank: [[u32; 3]; 6],
    /// r8-r12 of the modes other than FIQ, while in FIQ, and the reverse
    r8_12_other: [u32; 5],
    next: u32,
    event: Event,
    pub irq_line: bool,
    pub fiq_line: bool,
    pub steps: u64,
    /// Number of times each vector was taken (index = vector address / 4)
    pub taken: [u64; 8],
}

/// For each condition code, the values of the flags N Z C V, as a number, for which it holds: a bit each
const CONDITIONS: [u16; 16] = {
    let mut table = [0; 16];
    let mut flags = 0;
    while flags < 16 {
        let (n, z) = (flags & 8 != 0, flags & 4 != 0);
        let (c, v) = (flags & 2 != 0, flags & 1 != 0);
        let holds = [
            z,
            !z,
            c,
            !c,
            n,
            !n,
            v,
            !v,
            c && !z,
            !c || z,
            n == v,
            n != v,
            !z && n == v,
            z || n != v,
            true,
            true,
        ];
        let mut i = 0;
        while i < 16 {
            table[i] |= (holds[i] as u16) << flags;
            i += 1;
        }
        flags += 1;
    }
    table
};

fn bank_of(mode: u32) -> usize {
    match mode {
        FIQ => 1,
        IRQ => 2,
        SVC => 3,
        ABT => 4,
        UND => 5,
        _ => 0,
    }
}

pub fn mode_name(cpsr: u32) -> &'static str {
    match cpsr & 31 {
        USR => "usr",
        FIQ => "fiq",
        IRQ => "irq",
        SVC => "svc",
        ABT => "abt",
        UND => "und",
        SYS => "sys",
        _ => "???",
    }
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu {
    pub fn new() -> Self {
        Cpu {
            r: [0; 16],
            cpsr: SVC | I | F,
            bank: [[0; 3]; 6],
            r8_12_other: [0; 5],
            next: 0,
            event: Event::None,
            irq_line: false,
            fiq_line: false,
            steps: 0,
            taken: [0; 8],
        }
    }

    pub fn reg(&self, n: usize) -> u32 {
        self.r[n]
    }
    pub fn set_reg(&mut self, n: usize, v: u32) {
        self.r[n] = v
    }
    pub fn pc(&self) -> u32 {
        self.r[15]
    }
    /// Jump; bit 0 selects Thumb, as BX does.
    pub fn set_pc_bx(&mut self, a: u32) {
        self.cpsr = if a & 1 != 0 {
            self.cpsr | T
        } else {
            self.cpsr & !T
        };
        self.r[15] = if a & 1 != 0 { a & !1 } else { a & !3 };
    }
    pub fn cpsr(&self) -> u32 {
        self.cpsr
    }
    pub fn thumb(&self) -> bool {
        self.cpsr & T != 0
    }
    pub fn spsr(&self) -> u32 {
        let b = bank_of(self.cpsr & 31);
        if b == 0 {
            self.cpsr
        } else {
            self.bank[b][2]
        }
    }
    pub fn set_spsr(&mut self, v: u32) {
        let b = bank_of(self.cpsr & 31);
        if b != 0 {
            self.bank[b][2] = v & PSR_BITS
        }
    }
    /// Write the whole CPSR, switching register banks if the mode changes.
    pub fn set_cpsr(&mut self, v: u32) {
        let (old, new) = (self.cpsr & 31, v & 31);
        let (bo, bn) = (bank_of(old), bank_of(new));
        if bo != bn {
            self.bank[bo][0] = self.r[13];
            self.bank[bo][1] = self.r[14];
            self.r[13] = self.bank[bn][0];
            self.r[14] = self.bank[bn][1];
            if (bo == 1) != (bn == 1) {
                for i in 0..5 {
                    std::mem::swap(&mut self.r[8 + i], &mut self.r8_12_other[i]);
                }
            }
        }
        self.cpsr = v & PSR_BITS;
    }

    /// Register as an operand: r15 reads as the instruction's address + 8 (ARM) or + 4 (Thumb).
    #[inline(always)]
    fn rd(&self, n: u32) -> u32 {
        if n == 15 {
            self.r[15].wrapping_add(if self.thumb() { 4 } else { 8 })
        } else {
            self.r[n as usize]
        }
    }
    /// Write a register; writing r15 branches without changing state (ARMv4 behaviour, also for loads).
    #[inline(always)]
    fn wr(&mut self, n: u32, v: u32) {
        if n == 15 {
            self.next = v & if self.thumb() { !1 } else { !3 };
        } else {
            self.r[n as usize] = v;
        }
    }
    /// User-bank register, for LDM/STM with ^.
    fn user_reg(&mut self, n: u32) -> &mut u32 {
        let b = bank_of(self.cpsr & 31);
        match n {
            8..=12 if b == 1 => &mut self.r8_12_other[n as usize - 8],
            13 | 14 if b != 0 => &mut self.bank[0][n as usize - 13],
            _ => &mut self.r[n as usize],
        }
    }

    #[inline(always)]
    fn cond(&self, c: u32) -> bool {
        CONDITIONS[c as usize & 15] >> (self.cpsr >> 28) & 1 != 0
    }
    #[inline(always)]
    fn set_nz(&mut self, v: u32) {
        self.cpsr = (self.cpsr & !(N | Z)) | (v & N) | if v == 0 { Z } else { 0 };
    }
    #[inline(always)]
    fn set_c(&mut self, c: bool) {
        self.cpsr = if c { self.cpsr | C } else { self.cpsr & !C };
    }
    /// a + b + carry; sets N Z C V if asked.
    #[inline(always)]
    fn add(&mut self, a: u32, b: u32, carry: u32, flags: bool) -> u32 {
        let w = a as u64 + b as u64 + carry as u64;
        let r = w as u32;
        if flags {
            self.set_nz(r);
            self.set_c(w >> 32 != 0);
            let v = (!(a ^ b) & (a ^ r)) >> 31 != 0;
            self.cpsr = if v { self.cpsr | V } else { self.cpsr & !V };
        }
        r
    }
    #[inline(always)]
    fn sub(&mut self, a: u32, b: u32, flags: bool) -> u32 {
        self.add(a, !b, 1, flags)
    }
    fn carry(&self) -> u32 {
        self.cpsr >> 29 & 1
    }

    /// Barrel shifter with an amount from a register (0..255). Returns value and carry out.
    #[inline]
    fn shift_reg(&self, kind: u32, v: u32, n: u32) -> (u32, bool) {
        let c = self.cpsr & C != 0;
        if n == 0 {
            return (v, c);
        }
        match kind {
            0 => match n {
                1..=31 => (v << n, v >> (32 - n) & 1 != 0),
                32 => (0, v & 1 != 0),
                _ => (0, false),
            },
            1 => match n {
                1..=31 => (v >> n, v >> (n - 1) & 1 != 0),
                32 => (0, v >> 31 != 0),
                _ => (0, false),
            },
            2 => {
                if n < 32 {
                    (((v as i32) >> n) as u32, v >> (n - 1) & 1 != 0)
                } else {
                    (((v as i32) >> 31) as u32, v >> 31 != 0)
                }
            }
            _ => {
                let r = v.rotate_right(n & 31);
                (r, r >> 31 != 0)
            }
        }
    }
    /// Barrel shifter with a 5-bit immediate: 0 means LSR/ASR #32 and RRX.
    #[inline]
    fn shift_imm(&self, kind: u32, v: u32, n: u32) -> (u32, bool) {
        match (kind, n) {
            (0, 0) => (v, self.cpsr & C != 0),
            (1 | 2, 0) => self.shift_reg(kind, v, 32),
            (3, 0) => (v >> 1 | self.carry() << 31, v & 1 != 0),
            _ => self.shift_reg(kind, v, n),
        }
    }

    // Loads and stores with the ARM7TDMI's treatment of unaligned addresses.
    #[inline]
    fn load32<M: Memory>(&self, m: &mut M, a: u32) -> u32 {
        m.read32(a & !3).rotate_right((a & 3) * 8)
    }
    #[inline]
    fn load16<M: Memory>(&self, m: &mut M, a: u32) -> u32 {
        (m.read16(a & !1) as u32).rotate_right((a & 1) * 8)
    }
    #[inline]
    fn load16s<M: Memory>(&self, m: &mut M, a: u32) -> u32 {
        if a & 1 != 0 {
            m.read8(a) as i8 as i32 as u32
        } else {
            m.read16(a) as i16 as i32 as u32
        }
    }

    /// Enter an exception. `lr` is the value for the new mode's r14.
    pub fn exception(&mut self, vector: u32, mode: u32, lr: u32) {
        let old = self.cpsr;
        let mask = if vector == 0x1c || vector == 0 {
            I | F
        } else {
            I
        };
        self.set_cpsr((old & !(0x1f | T)) | mode | mask);
        self.bank[bank_of(mode)][2] = old;
        self.r[14] = lr;
        self.next = vector;
        self.r[15] = vector;
        self.taken[(vector / 4) as usize] += 1;
    }

    fn undefined(&mut self, op: u32) {
        let lr = self.r[15].wrapping_add(if self.thumb() { 2 } else { 4 });
        self.exception(4, UND, lr);
        self.event = Event::Undefined(op);
    }
    fn swi(&mut self, comment: u32) {
        let lr = self.r[15].wrapping_add(if self.thumb() { 2 } else { 4 });
        self.exception(8, SVC, lr);
        self.event = Event::Swi(comment);
    }

    /// Execute one instruction (or enter a pending interrupt first). Always inlined: that is a tenth faster.
    #[inline(always)]
    pub fn step<M: Memory>(&mut self, m: &mut M) -> Event {
        if self.fiq_line && self.cpsr & F == 0 {
            let lr = self.r[15].wrapping_add(4);
            self.exception(0x1c, FIQ, lr);
        } else if self.irq_line && self.cpsr & I == 0 {
            let lr = self.r[15].wrapping_add(4);
            self.exception(0x18, IRQ, lr);
        }
        self.event = Event::None;
        self.steps += 1;
        let pc = self.r[15];
        if self.thumb() {
            let op = m.fetch16(pc) as u32;
            self.next = pc.wrapping_add(2);
            self.exec_thumb(m, op);
        } else {
            let op = m.fetch32(pc);
            self.next = pc.wrapping_add(4);
            self.exec_arm(m, op);
        }
        self.r[15] = self.next;
        self.event
    }
}
