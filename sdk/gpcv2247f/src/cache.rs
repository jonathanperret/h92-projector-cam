//! The cache: 16 KiB in 4 ways, lines of 16 bytes, code and data together, writes passed on to the memory
//! (`soc/clocks-power.md`, Cache).
use crate::regs::cache::*;

pub const LINE: usize = 16;
const WAYS: u32 = 4;
const WAY_SIZE: usize = 0x1000;
const GO: u32 = 1 << 31;
const ON: u32 = 1;
const WRITE_BUFFER: u32 = 2;

/// Empties the cache and switches it on, with the write buffer, as the stock firmware does.
pub fn enable() {
    R_CACHE_CTRL.write(0);
    R_CACHE_CFG.write(0);
    for way in 0..WAYS {
        R_CACHE_INVALID_BANK.write(GO | way << 2);
    }
    R_CACHE_CTRL.write(ON | WRITE_BUFFER);
}

/// Waits until all that was written is in the memory. Before another master (DMA, display) reads it.
pub fn drain() {
    R_CACHE_DRAIN_WRITE_BUFFER.write(1);
}

/// Forgets what the cache holds of `len` bytes at `p`. After another master has written them. Nothing is lost, since
/// what the processor writes goes to the memory too; lines of other addresses may be forgotten with them.
pub fn invalidate<T>(p: *const T, len: usize) {
    drain();
    let start = p as usize & !(LINE - 1);
    let end = (p as usize + len).min(start + WAY_SIZE);
    for line in (start..end).step_by(LINE) {
        for way in 0..WAYS {
            R_CACHE_INVALID_LINE.write(GO | (line as u32 & 0xFF0) | way << 2);
        }
    }
}
