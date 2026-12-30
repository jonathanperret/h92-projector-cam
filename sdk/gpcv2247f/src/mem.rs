//! The addresses under which the SDRAM appears (`soc/memory-map.md`).

pub const SDRAM_SIZE: u32 = 0x80_0000;
const SDRAM: u32 = 0x2000_0000;
/// The flash, read-only: the first byte of its window. See `soc/spi-flash.md`.
pub const FLASH: *const u8 = 0xB000_0000 as *const u8;
pub const FLASH_SIZE: usize = 0x80_0000;
const UNCACHED: u32 = 0xA000_0000;

/// The address of `p` for DMA and the other masters: programs run in the copy of the SDRAM at 0, those want the
/// SDRAM's own address.
pub fn bus_address<T>(p: *const T) -> u32 {
    (p as u32 & (SDRAM_SIZE - 1)) | SDRAM
}

/// The address of `p` as the stock firmware gives it to the scalers, the codecs and the image processor: in the copy at 0.
pub fn low_address<T>(p: *const T) -> u32 {
    p as u32 & (SDRAM_SIZE - 1)
}

/// The same memory without the cache: what another master wrote can be read there at once.
pub fn uncached<T>(p: *const T) -> *const T {
    ((p as u32 & (SDRAM_SIZE - 1)) | UNCACHED) as *const T
}
pub fn uncached_mut<T>(p: *mut T) -> *mut T {
    uncached(p) as *mut T
}

/// Words behind an image in the memory that `start::jump` uses
pub const TAIL: usize = 32;
