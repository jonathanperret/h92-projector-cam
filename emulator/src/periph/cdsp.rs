//! CDSP, 0xD0800000: the image processor between the sensor and the scalers, and MIPI, 0xD0F00000, the input before
//! it. The same facts are in docs/hardware/soc/camera-input.md. Only
//! the frames, their interrupts and the colour matrix are modelled, no other work on the picture.
//!
//! Image processor (read in its interrupt handler, 0x50898; IRQ 0x2C):
//! +0x158 interrupt enable, +0x164 status, write 1 to clear: bit 4 counts frames (0x31EA0), bits 1, 2 and 7 say that
//!    measurements of the picture are ready (0x31FB4, 0x32084, 0x32384), bit 3 is an error (0x34840)
//! +0x680 enable and +0x67C status of a second group: bit 0 is counted too (0x34890)
//! +0x11C to +0x12C the colour matrix, by rows, two numbers of 10 bits in a word, 64 stands for 1 (0x52014). The
//!    effects of the Camera app are eight such matrices (*run*: buttons 7 and 8; their addresses are in 0x2EDD8)
//! +0x248 bit 0: the first group is pending, bit 1: the second
//!
//! MIPI input (read, 0x1CBE4 to 0x1CEE0): +0x00 bit 0 on, +0x14 height + 2 and width (1280x720).
//!
//! GUESS: the frame rate, and that all the interrupts of a frame come together at its end.
use crate::log::Model;
use crate::pixels::Line;

const FRAME: u32 = 1 << 4;
const MEASURED: u32 = 1 << 1 | 1 << 2 | 1 << 7;
/// GUESS: frames per second
const RATE: u64 = 30;

/// The matrix without an effect, 0xA52D8. The pictures of a scene are taken to be as this one makes them.
#[rustfmt::skip]
const NORMAL: [f32; 9] = [
     91.0, -25.0,  -2.0,
    -11.0,  91.0, -16.0,
      0.0, -62.0, 125.0,
];

#[derive(Default)]
pub struct Cdsp {
    matrix: [u32; 5],
    enable: [u32; 2],
    status: [u32; 2],
    mipi_on: bool,
    elapsed: u64,
    pub frames: u64,
}

impl Cdsp {
    /// GUESS: how long the lines of a frame take, in clock cycles; the rest of its time is a pause
    pub fn lines_time(hz: u64) -> u64 {
        hz / RATE * 9 / 10
    }

    /// Gives true at the end of a frame, when the next one starts.
    pub fn advance(&mut self, cycles: u64, hz: u64) -> bool {
        if !self.mipi_on {
            return false;
        }
        self.elapsed += cycles;
        let end = self.elapsed >= hz / RATE;
        if end {
            self.elapsed = 0;
            self.frames += 1;
            self.status[0] |= FRAME | MEASURED;
            self.status[1] |= 1;
        }
        end
    }

    /// GUESS: the matrix works on the brightness values as they are, before any other correction.
    pub fn colour(&self, lines: &mut [Line]) {
        let m: [f32; 9] = std::array::from_fn(|i| {
            ((self.matrix[i / 2] >> (12 * (i % 2)) << 22) as i32 >> 22) as f32
        });
        if m == NORMAL || m == [0.0; 9] {
            return;
        }
        let back = inverse(&NORMAL);
        let all: [f32; 9] =
            std::array::from_fn(|i| (0..3).map(|k| m[i / 3 * 3 + k] * back[3 * k + i % 3]).sum());
        for p in lines.iter_mut().flat_map(|l| &mut l.pixels) {
            let old = p.map(f32::from);
            *p = std::array::from_fn(|r| {
                (0..3).map(|c| all[3 * r + c] * old[c]).sum::<f32>().round() as u8
            });
        }
    }

    fn group(&self, i: usize) -> bool {
        self.status[i] & self.enable[i] != 0
    }

    pub fn read(&self, o: u32) -> Option<(u32, Model)> {
        let v = match o {
            0x11c..=0x12c => self.matrix[(o as usize - 0x11c) / 4],
            0x158 => self.enable[0],
            0x164 => self.status[0],
            0x680 => self.enable[1],
            0x67c => self.status[1],
            0x248 => self.group(0) as u32 | (self.group(1) as u32) << 1,
            _ => return None,
        };
        Some((v, Model::Modelled))
    }

    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0x11c..=0x12c => self.matrix[(o as usize - 0x11c) / 4] = v,
            0x158 => self.enable[0] = v,
            0x164 => self.status[0] &= !v,
            0x680 => self.enable[1] = v,
            0x67c => self.status[1] &= !v,
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }

    pub fn mipi_write(&mut self, o: u32, v: u32) -> Model {
        if o != 0 {
            return Model::Unmodelled;
        }
        self.mipi_on = v & 1 != 0;
        Model::Modelled
    }

    pub fn pending(&self) -> bool {
        self.group(0) || self.group(1)
    }
}

fn inverse(m: &[f32; 9]) -> [f32; 9] {
    // Cofactors, with the rows and columns taken round
    let at = |r: usize, c: usize| m[r % 3 * 3 + c % 3];
    let cofactor = |r, c| at(r + 1, c + 1) * at(r + 2, c + 2) - at(r + 1, c + 2) * at(r + 2, c + 1);
    let whole: f32 = (0..3).map(|c| at(0, c) * cofactor(0, c)).sum();
    std::array::from_fn(|i| cofactor(i % 3, i / 3) / whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn through(matrix: [i32; 9], pixel: [u8; 3]) -> [u8; 3] {
        let mut c = Cdsp::default();
        for (i, p) in matrix.chunks(2).enumerate() {
            let high = p.get(1).copied().unwrap_or(0);
            let v = p[0] as u32 & 0x3ff | (high as u32 & 0x3ff) << 12;
            c.write(0x11c + 4 * i as u32, v);
        }
        let mut lines = [Line {
            yuv: false,
            pixels: vec![pixel],
        }];
        c.colour(&mut lines);
        lines[0].pixels[0]
    }

    /// The matrices at 0xA52D8 and 0xA6B90
    #[test]
    fn normal_and_grey() {
        let normal = NORMAL.map(|v| v as i32);
        assert_eq!(through(normal, [10, 200, 90]), [10, 200, 90]);
        let [r, g, b] = through([21; 9], [10, 200, 90]);
        assert!(r == g && g == b && r > 0);
        // 21 * 3 is a little less than 64, and so is the last row of the normal matrix
        assert_eq!(through([21; 9], [255; 3]), [252; 3]);
    }

    #[test]
    fn frames_interrupt() {
        let mut c = Cdsp::default();
        c.write(0x158, 0x18);
        assert!(!c.advance(1000, 30));
        c.mipi_write(0, 1);
        assert!(c.advance(1, 30));
        assert!(c.pending());
        assert_eq!(c.read(0x248).unwrap().0, 1);
        c.write(0x164, 0xff);
        assert!(!c.pending());
    }
}
