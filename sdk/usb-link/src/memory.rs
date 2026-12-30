//! What the computer may read and write (`soc/memory-map.md`).
use core::ops::Range;
use gpcv2247f::mem::SDRAM_SIZE;

const MEMORY: [Range<u32>; 4] = [
    0..SDRAM_SIZE,
    0x2000_0000..0x2000_0000 + SDRAM_SIZE,
    0xA000_0000..0xA000_0000 + SDRAM_SIZE,
    0xF800_0000..0xF800_1000,
];
const REGISTERS: [Range<u32>; 2] = [0xC000_0000..0xE000_0000, 0xFF00_0000..0xFF00_0100];
/// The flash's window and the BootROM
const READ_ONLY: [Range<u32>; 2] = [0xB000_0000..0xB080_0000, 0xF000_0000..0xF000_8000];
/// By these registers the flash could be changed.
const FLASH_CONTROLLER: Range<u32> = 0xC001_0000..0xC002_0000;

fn within(ranges: &[Range<u32>], at: u32, length: usize) -> bool {
    ranges
        .iter()
        .any(|r| r.contains(&at) && length <= (r.end - at) as usize)
}
/// Words only: registers have no smaller parts.
pub fn may_read(at: u32, length: usize) -> bool {
    at.is_multiple_of(4)
        && [&MEMORY[..], &REGISTERS, &READ_ONLY]
            .iter()
            .any(|r| within(r, at, length))
}
pub fn may_write(at: u32, length: usize) -> bool {
    at.is_multiple_of(4)
        && length.is_multiple_of(4)
        && [&MEMORY[..], &REGISTERS].iter().any(|r| within(r, at, length))
        && !FLASH_CONTROLLER.contains(&at)
        && !(at..at + length as u32).contains(&FLASH_CONTROLLER.start)
}

/// `at`: [`may_read`]
#[cfg(target_os = "none")]
pub fn read(at: u32, to: &mut [u8]) {
    for (i, part) in to.chunks_mut(4).enumerate() {
        // Rust has no pointer to address 0. SAFETY: checked by the caller; the computer's programs know what they read
        let word: u32;
        unsafe { core::arch::asm!("ldr {w}, [{a}]", w = out(reg) word, a = in(reg) at + 4 * i as u32) };
        part.copy_from_slice(&word.to_le_bytes()[..part.len()]);
    }
}
/// `at`: [`may_write`]
#[cfg(target_os = "none")]
pub fn write(at: u32, data: &[u8]) {
    for (i, word) in data.as_chunks().0.iter().enumerate() {
        // SAFETY: as for `read`
        unsafe {
            core::arch::asm!("str {w}, [{a}]", w = in(reg) u32::from_le_bytes(*word), a = in(reg) at + 4 * i as u32)
        };
    }
    gpcv2247f::cache::drain();
}
/// On the computer there is no such memory: a word is its own address.
#[cfg(not(target_os = "none"))]
pub fn read(at: u32, to: &mut [u8]) {
    for (i, part) in to.chunks_mut(4).enumerate() {
        part.copy_from_slice(&(at + 4 * i as u32).to_le_bytes()[..part.len()]);
    }
}
#[cfg(not(target_os = "none"))]
pub fn write(_: u32, _: &[u8]) {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_allowed() {
        assert!(may_read(0, 4096) && may_read(0xB07F_F000, 4096) && may_read(0xF000_7000, 4096));
        assert!(!may_read(0xB07F_F004, 4096) && !may_read(2, 4) && !may_read(0x80_0000, 4));
        assert!(may_write(0x7F_FFFC, 4) && may_write(0xC000_0004, 4) && may_write(0xD000_002C, 4));
        // Not the flash: its window, its controller, nor a range that runs into it
        assert!(!may_write(0xB000_0000, 4) && !may_write(0x3000_0000, 4) && !may_write(0xC001_0004, 4));
        assert!(!may_write(0xC000_FFFC, 8) && may_write(0xC000_FFFC, 4) && !may_write(0xF000_0000, 4));
        assert!(!may_write(0, 6) && !may_write(u32::MAX - 3, 4));
    }
}
