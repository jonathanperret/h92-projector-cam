//! Access to one 32-bit register.
use crate::time::{wait_until, Micros};
use crate::TimedOut;

/// The address of a register. Reading or writing one may have effects of its own: see its page of the reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reg(u32);

impl Reg {
    /// # Safety
    /// `address` must be that of a register, and whoever uses it must own the peripheral.
    pub const unsafe fn at(address: u32) -> Reg {
        Reg(address)
    }
    /// The register `n` steps of `stride` bytes further: for repeated parts of a peripheral.
    pub const fn step(self, n: usize, stride: u32) -> Reg {
        Reg(self.0 + n as u32 * stride)
    }
    pub const fn address(self) -> u32 {
        self.0
    }
    #[inline(always)]
    pub fn read(self) -> u32 {
        // SAFETY: `at` promises a register
        unsafe { (self.0 as *const u32).read_volatile() }
    }
    #[inline(always)]
    pub fn write(self, value: u32) {
        // SAFETY: `at` promises a register
        unsafe { (self.0 as *mut u32).write_volatile(value) }
    }
    /// Reads, changes, writes. Not atomic: use a critical section if an interrupt handler changes the same register.
    #[inline(always)]
    pub fn modify(self, change: impl FnOnce(u32) -> u32) {
        self.write(change(self.read()))
    }
    #[inline(always)]
    pub fn set(self, bits: u32) {
        self.modify(|v| v | bits)
    }
    #[inline(always)]
    pub fn clear(self, bits: u32) {
        self.modify(|v| v & !bits)
    }
    /// Whether any of `bits` is 1.
    #[inline(always)]
    pub fn any(self, bits: u32) -> bool {
        self.read() & bits != 0
    }
    /// Waits until any of `bits` is 1.
    pub fn wait_set(self, bits: u32, limit: Micros) -> Result<(), TimedOut> {
        wait_until(limit, || self.any(bits))
    }
    /// Waits until all of `bits` are 0.
    pub fn wait_clear(self, bits: u32, limit: Micros) -> Result<(), TimedOut> {
        wait_until(limit, || !self.any(bits))
    }
}
