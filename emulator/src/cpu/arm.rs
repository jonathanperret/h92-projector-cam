//! ARM (32-bit) instructions.
use super::*;

impl Cpu {
    #[inline(always)]
    pub(super) fn exec_arm<M: Memory>(&mut self, m: &mut M, op: u32) {
        let cond = op >> 28;
        if cond != 14 {
            if cond == 15 {
                // "Never" in ARMv4, unpredictable. ARMv5 put BLX and others here: seeing one means the code took a
                // wrong turn or the core is not an ARMv4T.
                return self.undefined(op);
            }
            if !self.cond(cond) {
                return;
            }
        }
        match op >> 25 & 7 {
            0 => {
                if op & 0x90 == 0x90 {
                    if op & 0x60 == 0 {
                        self.arm_mul_swp(m, op)
                    } else {
                        self.arm_half(m, op)
                    }
                } else if op & 0x0190_0000 == 0x0100_0000 {
                    self.arm_misc(op)
                } else {
                    self.arm_alu(op)
                }
            }
            1 => {
                if op & 0x0190_0000 == 0x0100_0000 {
                    self.arm_misc(op)
                } else {
                    self.arm_alu(op)
                }
            }
            2 => self.arm_ldr(m, op),
            3 => {
                if op & 0x10 != 0 {
                    self.undefined(op)
                } else {
                    self.arm_ldr(m, op)
                }
            }
            4 => self.arm_ldm(m, op),
            5 => {
                if op & 1 << 24 != 0 {
                    self.r[14] = self.r[15].wrapping_add(4);
                }
                let off = ((op << 8) as i32 >> 6) as u32;
                self.next = self.r[15].wrapping_add(8).wrapping_add(off);
            }
            7 if op & 1 << 24 != 0 => self.swi(op & 0xff_ffff),
            // Coprocessor instructions: no coprocessor answers on an ARM7TDMI.
            _ => self.undefined(op),
        }
    }

    #[inline(always)]
    fn arm_alu(&mut self, op: u32) {
        let mut pc_adj = 0;
        let (b, c) = if op & 1 << 25 != 0 {
            let rot = op >> 7 & 30;
            let v = (op & 0xff).rotate_right(rot);
            (
                v,
                if rot == 0 {
                    self.cpsr & C != 0
                } else {
                    v >> 31 != 0
                },
            )
        } else if op & 0x10 == 0 {
            self.shift_imm(op >> 5 & 3, self.rd(op & 15), op >> 7 & 31)
        } else {
            // A shift amount from a register takes one more cycle: r15 reads as + 12.
            pc_adj = 4;
            let rm = op & 15;
            let v = self.rd(rm).wrapping_add(if rm == 15 { 4 } else { 0 });
            self.shift_reg(op >> 5 & 3, v, self.rd(op >> 8 & 15) & 0xff)
        };
        let rn = op >> 16 & 15;
        let a = self.rd(rn).wrapping_add(if rn == 15 { pc_adj } else { 0 });
        let rd = op >> 12 & 15;
        // With S and Rd = r15 the flags come from the SPSR instead.
        let s = op & 1 << 20 != 0;
        let f = s && rd != 15;
        let code = op >> 21 & 15;
        let cy = self.carry();
        let r = match code {
            0 | 8 => a & b,
            1 | 9 => a ^ b,
            2 => self.sub(a, b, f),
            3 => self.sub(b, a, f),
            4 => self.add(a, b, 0, f),
            5 => self.add(a, b, cy, f),
            6 => self.add(a, !b, cy, f),
            7 => self.add(b, !a, cy, f),
            10 => self.sub(a, b, true),
            11 => self.add(a, b, 0, true),
            12 => a | b,
            13 => b,
            14 => a & !b,
            _ => !b,
        };
        let test = (8..12).contains(&code);
        if matches!(code, 0 | 1 | 8 | 9 | 12..=15) && (f || test) {
            self.set_nz(r);
            self.set_c(c);
        }
        if test {
            return;
        }
        if s && rd == 15 {
            let sp = self.spsr();
            self.set_cpsr(sp);
        }
        self.wr(rd, r);
    }

    /// MRS, MSR, BX: the data-processing encodings TST..CMN without S.
    fn arm_misc(&mut self, op: u32) {
        if op & 0x0fff_fff0 == 0x012f_ff10 {
            let t = self.rd(op & 15);
            self.cpsr = if t & 1 != 0 {
                self.cpsr | T
            } else {
                self.cpsr & !T
            };
            self.next = if t & 1 != 0 { t & !1 } else { t & !3 };
        } else if op & 0x0fbf_0fff == 0x010f_0000 {
            let v = if op & 1 << 22 != 0 {
                self.spsr()
            } else {
                self.cpsr
            };
            self.wr(op >> 12 & 15, v);
        } else if op & 0x0fb0_fff0 == 0x0120_f000 || op & 0x0fb0_f000 == 0x0320_f000 {
            let v = if op & 1 << 25 != 0 {
                (op & 0xff).rotate_right(op >> 7 & 30)
            } else {
                self.rd(op & 15)
            };
            let mut mask = 0;
            for i in 0..4 {
                if op & 1 << (16 + i) != 0 {
                    mask |= 0xff << (8 * i);
                }
            }
            if op & 1 << 22 != 0 {
                let s = self.spsr();
                self.set_spsr(s & !mask | v & mask);
            } else {
                if self.cpsr & 31 == USR {
                    mask &= 0xff00_0000;
                }
                mask &= !T;
                self.set_cpsr(self.cpsr & !mask | v & mask);
            }
        } else {
            self.undefined(op)
        }
    }

    fn arm_mul_swp<M: Memory>(&mut self, m: &mut M, op: u32) {
        let (rd, rn, rs, rm) = (op >> 16 & 15, op >> 12 & 15, op >> 8 & 15, op & 15);
        let s = op & 1 << 20 != 0;
        match op >> 23 & 3 {
            0 if op & 1 << 22 == 0 => {
                let mut r = self.rd(rm).wrapping_mul(self.rd(rs));
                if op & 1 << 21 != 0 {
                    r = r.wrapping_add(self.rd(rn));
                }
                self.wr(rd, r);
                if s {
                    self.set_nz(r); // C is meaningless on ARMv4; left alone here
                }
            }
            1 => {
                let (a, b) = (self.rd(rm), self.rd(rs));
                let mut r = if op & 1 << 22 != 0 {
                    (a as i32 as i64).wrapping_mul(b as i32 as i64) as u64
                } else {
                    a as u64 * b as u64
                };
                if op & 1 << 21 != 0 {
                    r = r.wrapping_add((self.rd(rd) as u64) << 32 | self.rd(rn) as u64);
                }
                self.wr(rn, r as u32);
                self.wr(rd, (r >> 32) as u32);
                if s {
                    self.set_nz((r >> 32) as u32);
                    if r != 0 {
                        self.cpsr &= !Z;
                    }
                }
            }
            2 if op & 0x0030_0f00 == 0 => {
                // SWP: here rd is the base, rn the destination
                let a = self.rd(rd);
                let v = self.rd(rm);
                let old = if op & 1 << 22 != 0 {
                    let o = m.read8(a) as u32;
                    m.write8(a, v as u8);
                    o
                } else {
                    let o = self.load32(m, a);
                    m.write32(a & !3, v);
                    o
                };
                self.wr(rn, old);
            }
            _ => self.undefined(op),
        }
    }

    /// LDRH, STRH, LDRSB, LDRSH
    fn arm_half<M: Memory>(&mut self, m: &mut M, op: u32) {
        let (rn, rd) = (op >> 16 & 15, op >> 12 & 15);
        let off = if op & 1 << 22 != 0 {
            op >> 4 & 0xf0 | op & 15
        } else {
            self.rd(op & 15)
        };
        let base = self.rd(rn);
        let moved = if op & 1 << 23 != 0 {
            base.wrapping_add(off)
        } else {
            base.wrapping_sub(off)
        };
        let pre = op & 1 << 24 != 0;
        let a = if pre { moved } else { base };
        let wb = !pre || op & 1 << 21 != 0;
        let load = op & 1 << 20 != 0;
        if load {
            let v = match op >> 5 & 3 {
                1 => self.load16(m, a),
                2 => m.read8(a) as i8 as i32 as u32,
                _ => self.load16s(m, a),
            };
            if wb {
                self.wr(rn, moved);
            }
            self.wr(rd, v);
        } else {
            if op >> 5 & 3 != 1 {
                return self.undefined(op); // LDRD/STRD: ARMv5TE
            }
            let v = self.rd(rd).wrapping_add(if rd == 15 { 4 } else { 0 });
            m.write16(a & !1, v as u16);
            if wb {
                self.wr(rn, moved);
            }
        }
    }

    #[inline(always)]
    fn arm_ldr<M: Memory>(&mut self, m: &mut M, op: u32) {
        let (rn, rd) = (op >> 16 & 15, op >> 12 & 15);
        let off = if op & 1 << 25 == 0 {
            op & 0xfff
        } else {
            self.shift_imm(op >> 5 & 3, self.rd(op & 15), op >> 7 & 31)
                .0
        };
        let base = self.rd(rn);
        let moved = if op & 1 << 23 != 0 {
            base.wrapping_add(off)
        } else {
            base.wrapping_sub(off)
        };
        let pre = op & 1 << 24 != 0;
        let a = if pre { moved } else { base };
        // Post-indexed with W set is LDRT/STRT: same thing here, there is no memory protection.
        let wb = !pre || op & 1 << 21 != 0;
        let byte = op & 1 << 22 != 0;
        if op & 1 << 20 != 0 {
            let v = if byte {
                m.read8(a) as u32
            } else {
                self.load32(m, a)
            };
            if wb {
                self.wr(rn, moved);
            }
            self.wr(rd, v);
        } else {
            let v = self.rd(rd).wrapping_add(if rd == 15 { 4 } else { 0 });
            if byte {
                m.write8(a, v as u8)
            } else {
                m.write32(a & !3, v)
            }
            if wb {
                self.wr(rn, moved);
            }
        }
    }

    fn arm_ldm<M: Memory>(&mut self, m: &mut M, op: u32) {
        let rn = op >> 16 & 15;
        let list = op & 0xffff;
        if list == 0 || rn == 15 {
            // ARM7TDMI: an empty list transfers r15 and moves the base by 0x40. Not relied on: report it.
            self.event = Event::Unpredictable(op);
            return;
        }
        let load = op & 1 << 20 != 0;
        let psr = op & 1 << 22 != 0;
        let wb = op & 1 << 21 != 0;
        let up = op & 1 << 23 != 0;
        let base = self.rd(rn);
        let n = list.count_ones() * 4;
        let end = if up {
            base.wrapping_add(n)
        } else {
            base.wrapping_sub(n)
        };
        let mut a = if up { base } else { end };
        // increment-before and decrement-after start one word higher
        if (op & 1 << 24 != 0) == up {
            a = a.wrapping_add(4);
        }
        let user = psr && !(load && list & 0x8000 != 0);
        if load {
            if wb {
                self.wr(rn, end); // a loaded base wins over the write-back
            }
            for i in 0..16 {
                if list & 1 << i != 0 {
                    let v = m.read32(a & !3);
                    a = a.wrapping_add(4);
                    if i == 15 {
                        if psr {
                            let s = self.spsr();
                            self.set_cpsr(s);
                        }
                        self.wr(15, v);
                    } else if user {
                        *self.user_reg(i) = v;
                    } else {
                        self.r[i as usize] = v;
                    }
                }
            }
        } else {
            let mut first = true;
            for i in 0..16 {
                if list & 1 << i != 0 {
                    let v = if i == 15 {
                        self.r[15].wrapping_add(12)
                    } else if user {
                        *self.user_reg(i)
                    } else {
                        self.r[i as usize]
                    };
                    m.write32(a & !3, v);
                    a = a.wrapping_add(4);
                    if first && wb {
                        self.wr(rn, end); // the base is stored unchanged only if it is the first of the list
                    }
                    first = false;
                }
            }
        }
    }
}
