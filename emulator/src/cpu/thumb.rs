//! Thumb (16-bit) instructions of ARMv4T.
use super::*;

impl Cpu {
    // The block-transfer instructions walk a register-list bitmask, so `i` is a bit
    // position that also indexes the register file: an iterator would hide that.
    #[allow(clippy::needless_range_loop)]
    #[inline(always)]
    pub(super) fn exec_thumb<M: Memory>(&mut self, m: &mut M, op: u32) {
        let lo = |s: u32| (op >> s & 7) as usize;
        match op >> 12 {
            0 | 1 => {
                if op >> 11 & 3 == 3 {
                    let a = self.r[lo(3)];
                    let b = if op & 1 << 10 != 0 {
                        op >> 6 & 7
                    } else {
                        self.r[lo(6)]
                    };
                    self.r[lo(0)] = if op & 1 << 9 != 0 {
                        self.sub(a, b, true)
                    } else {
                        self.add(a, b, 0, true)
                    };
                } else {
                    let (r, c) = self.shift_imm(op >> 11 & 3, self.r[lo(3)], op >> 6 & 31);
                    self.r[lo(0)] = r;
                    self.set_nz(r);
                    self.set_c(c);
                }
            }
            2 | 3 => {
                let (d, i) = (lo(8), op & 0xff);
                let a = self.r[d];
                match op >> 11 & 3 {
                    0 => {
                        self.r[d] = i;
                        self.set_nz(i);
                    }
                    1 => {
                        self.sub(a, i, true);
                    }
                    2 => self.r[d] = self.add(a, i, 0, true),
                    _ => self.r[d] = self.sub(a, i, true),
                }
            }
            4 => match op >> 10 & 3 {
                0 => self.thumb_alu(op),
                1 => {
                    let (d, s) = (op & 7 | op >> 4 & 8, op >> 3 & 15);
                    let b = self.rd(s);
                    match op >> 8 & 3 {
                        0 => {
                            let v = self.rd(d).wrapping_add(b);
                            self.wr(d, v);
                        }
                        1 => {
                            self.sub(self.rd(d), b, true);
                        }
                        2 => self.wr(d, b),
                        _ => {
                            if op & 0x80 != 0 {
                                return self.undefined(op); // BLX: ARMv5T
                            }
                            // rd() gives the address + 4 for r15; bit 1 is dropped when going to ARM state
                            self.cpsr = if b & 1 != 0 {
                                self.cpsr | T
                            } else {
                                self.cpsr & !T
                            };
                            self.next = if b & 1 != 0 { b & !1 } else { b & !3 };
                        }
                    }
                }
                _ => {
                    let a = (self.rd(15) & !3).wrapping_add((op & 0xff) * 4);
                    self.r[lo(8)] = m.read32(a);
                }
            },
            5 => {
                let a = self.r[lo(3)].wrapping_add(self.r[lo(6)]);
                let d = lo(0);
                match op >> 9 & 7 {
                    0 => m.write32(a & !3, self.r[d]),
                    1 => m.write16(a & !1, self.r[d] as u16),
                    2 => m.write8(a, self.r[d] as u8),
                    3 => self.r[d] = m.read8(a) as i8 as i32 as u32,
                    4 => self.r[d] = self.load32(m, a),
                    5 => self.r[d] = self.load16(m, a),
                    6 => self.r[d] = m.read8(a) as u32,
                    _ => self.r[d] = self.load16s(m, a),
                }
            }
            6 | 7 => {
                let i = op >> 6 & 31;
                let (b, d) = (self.r[lo(3)], lo(0));
                match op >> 11 & 3 {
                    0 => m.write32(b.wrapping_add(i * 4) & !3, self.r[d]),
                    1 => self.r[d] = self.load32(m, b.wrapping_add(i * 4)),
                    2 => m.write8(b.wrapping_add(i), self.r[d] as u8),
                    _ => self.r[d] = m.read8(b.wrapping_add(i)) as u32,
                }
            }
            8 => {
                let a = self.r[lo(3)].wrapping_add((op >> 6 & 31) * 2);
                let d = lo(0);
                if op & 1 << 11 != 0 {
                    self.r[d] = self.load16(m, a);
                } else {
                    m.write16(a & !1, self.r[d] as u16);
                }
            }
            9 => {
                let a = self.r[13].wrapping_add((op & 0xff) * 4);
                let d = lo(8);
                if op & 1 << 11 != 0 {
                    self.r[d] = self.load32(m, a);
                } else {
                    m.write32(a & !3, self.r[d]);
                }
            }
            10 => {
                let b = if op & 1 << 11 != 0 {
                    self.r[13]
                } else {
                    self.rd(15) & !3
                };
                self.r[lo(8)] = b.wrapping_add((op & 0xff) * 4);
            }
            11 => match op >> 8 & 15 {
                0 => {
                    let i = (op & 0x7f) * 4;
                    self.r[13] = if op & 0x80 != 0 {
                        self.r[13].wrapping_sub(i)
                    } else {
                        self.r[13].wrapping_add(i)
                    };
                }
                4 | 5 => {
                    let list = op & 0xff | (op & 0x100) << 6;
                    if list == 0 {
                        self.event = Event::Unpredictable(op);
                        return;
                    }
                    let mut a = self.r[13].wrapping_sub(list.count_ones() * 4);
                    self.r[13] = a;
                    for i in 0..15 {
                        if list & 1 << i != 0 {
                            m.write32(a & !3, self.r[i]);
                            a = a.wrapping_add(4);
                        }
                    }
                }
                12 | 13 => {
                    let list = op & 0xff | (op & 0x100) << 7;
                    if list == 0 {
                        self.event = Event::Unpredictable(op);
                        return;
                    }
                    let mut a = self.r[13];
                    for i in 0..16 {
                        if list & 1 << i != 0 {
                            let v = m.read32(a & !3);
                            a = a.wrapping_add(4);
                            self.wr(i, v); // POP {pc} does not change state on ARMv4T
                        }
                    }
                    self.r[13] = a;
                }
                _ => self.undefined(op), // includes BKPT: ARMv5T
            },
            12 => {
                let (b, list) = (lo(8), op & 0xff);
                if list == 0 {
                    self.event = Event::Unpredictable(op);
                    return;
                }
                let mut a = self.r[b];
                let end = a.wrapping_add(list.count_ones() * 4);
                if op & 1 << 11 != 0 {
                    self.r[b] = end;
                    for i in 0..8 {
                        if list & 1 << i != 0 {
                            self.r[i] = m.read32(a & !3);
                            a = a.wrapping_add(4);
                        }
                    }
                } else {
                    for i in 0..8 {
                        if list & 1 << i != 0 {
                            m.write32(a & !3, self.r[i]);
                            a = a.wrapping_add(4);
                            self.r[b] = end;
                        }
                    }
                }
            }
            13 => match op >> 8 & 15 {
                15 => self.swi(op & 0xff),
                14 => self.undefined(op),
                c => {
                    if self.cond(c) {
                        self.next = self
                            .rd(15)
                            .wrapping_add(((op & 0xff) as i8 as i32 * 2) as u32);
                    }
                }
            },
            14 => {
                if op & 1 << 11 != 0 {
                    return self.undefined(op); // second half of BLX: ARMv5T
                }
                self.next = self.rd(15).wrapping_add(((op << 21) as i32 >> 20) as u32);
            }
            _ => {
                let off = op & 0x7ff;
                if op & 1 << 11 == 0 {
                    self.r[14] = self.rd(15).wrapping_add(((off << 21) as i32 >> 9) as u32);
                } else {
                    let t = self.r[14].wrapping_add(off << 1);
                    self.r[14] = self.r[15].wrapping_add(2) | 1;
                    self.next = t & !1;
                }
            }
        }
    }

    fn thumb_alu(&mut self, op: u32) {
        let d = (op & 7) as usize;
        let (a, b) = (self.r[d], self.r[(op >> 3 & 7) as usize]);
        let cy = self.carry();
        let r = match op >> 6 & 15 {
            0 => a & b,
            1 => a ^ b,
            k @ (2 | 3 | 4 | 7) => {
                let kind = [0, 0, 0, 1, 2, 0, 0, 3][k as usize];
                let (r, c) = self.shift_reg(kind, a, b & 0xff);
                self.set_c(c);
                r
            }
            5 => {
                self.r[d] = self.add(a, b, cy, true);
                return;
            }
            6 => {
                self.r[d] = self.add(a, !b, cy, true);
                return;
            }
            8 => {
                self.set_nz(a & b);
                return;
            }
            9 => {
                self.r[d] = self.sub(0, b, true);
                return;
            }
            10 => {
                self.sub(a, b, true);
                return;
            }
            11 => {
                self.add(a, b, 0, true);
                return;
            }
            12 => a | b,
            13 => a.wrapping_mul(b),
            14 => a & !b,
            _ => !b,
        };
        self.r[d] = r;
        self.set_nz(r);
    }
}
