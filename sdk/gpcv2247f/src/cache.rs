//! The cache: 16 KiB in 4 ways, lines of 16 bytes, code and data together, writes passed on to the memory
//! (`soc/clocks-power.md`, Cache).
use crate::mem::SDRAM_SIZE;
use crate::regs::cache::*;

pub const LINE: usize = 16;
const WAYS: u32 = 4;
/// Go, and forget: the form that was tried on the camera
const FORGET: u32 = 1 << 31 | 1;
const ON: u32 = 1;
const WRITE_BUFFER: u32 = 2;
/// The size of a range that was tried on the camera
const RANGE: usize = 256;
/// From this size on, forgetting everything takes less time than the ranges
const LARGE: usize = 5 * RANGE;

/// Empties the cache and switches it on, with the write buffer, as the stock firmware does.
pub fn enable() {
    R_CACHE_CTRL.write(0);
    R_CACHE_CFG.write(0);
    forget_all();
    R_CACHE_CTRL.write(ON | WRITE_BUFFER);
}

fn forget_all() {
    for way in 0..WAYS {
        R_CACHE_INVALID_BANK.write(FORGET | way << 2);
    }
}

/// Waits until all that was written is in the memory. Before another master (DMA, display) reads it.
pub fn drain() {
    R_CACHE_DRAIN_WRITE_BUFFER.write(1);
}

/// Forgets what the cache holds of `len` bytes at `p`. After another master has written them. Nothing is lost, since
/// what the processor writes goes to the memory too; other addresses may be forgotten with them.
pub fn invalidate<T>(p: *const T, len: usize) {
    drain();
    let (start, end) = lines(p as usize & (SDRAM_SIZE as usize - 1), len);
    if end - start >= LARGE {
        return forget_all();
    }
    for at in (start..end).step_by(RANGE) {
        // Two writes for one command: an interrupt handler may want the same
        critical_section::with(|_| {
            R_CACHE_INVALID_RANGE_SEZE.write(RANGE.min(end - at) as u32);
            R_CACHE_INVALID_RANGE_ADDR.write(FORGET | at as u32);
        })
    }
}

/// The whole lines around `len` bytes at `start`: first address, and the one after the last.
fn lines(start: usize, len: usize) -> (usize, usize) {
    if len == 0 {
        return (start, start);
    }
    (start & !(LINE - 1), (start + len).next_multiple_of(LINE))
}

#[cfg(test)]
mod tests {
    use super::lines;
    #[test]
    fn whole_lines() {
        assert_eq!(lines(0x100, 16), (0x100, 0x110));
        assert_eq!(lines(0x10F, 2), (0x100, 0x120));
        assert_eq!(lines(0x105, 0), (0x105, 0x105));
    }
}
