//! Interrupts: the processor's mask, the controller, and one handler for each line (`soc/interrupts.md`).
use crate::regs::int::*;
use core::cell::Cell;
use critical_section::Mutex;

/// The lines that are known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Irq {
    Rtc = 0x11,
    External2 = 0x15,
    External1 = 0x16,
    Timer7 = 0x17,
    Timer6 = 0x18,
    Timer5 = 0x1C,
    Scaler1 = 0x1F,
    Scaler0 = 0x20,
    ExtRtc = 0x23,
    /// The panel's refresh, on the H92
    External0 = 0x26,
    I2c = 0x28,
    Timer3 = 0x29,
    Timer2 = 0x2A,
    Cdsp = 0x2C,
    AdcAuto = 0x2F,
    Mipi = 0x30,
    Timer1 = 0x31,
    Timer4 = 0x32,
    Codec1 = 0x34,
    Usb = 0x35,
    Codec0 = 0x37,
    Dma = 0x38,
    Timer0 = 0x39,
    Display = 0x3B,
    Adc = 0x3D,
    ImageConverter = 0x40,
}

pub(crate) type Handler = Cell<Option<fn()>>;
static HANDLERS: Mutex<[Handler; 65]> = Mutex::new([const { Cell::new(None) }; 65]);

/// The mask register of a line, and its bit there.
fn mask(irq: Irq) -> (crate::reg::Reg, u32) {
    let n = irq as u32;
    if n > 32 {
        (R_INT_IRQMASK, 1 << (64 - n))
    } else {
        (IRQMASK_LOW, 1 << (32 - n))
    }
}

/// Gives the line a handler and lets it through. The handler must clear the peripheral's own flag, and be short: no
/// other interrupt is served meanwhile.
pub fn listen(irq: Irq, handler: fn()) {
    critical_section::with(|cs| {
        HANDLERS.borrow(cs)[irq as usize].set(Some(handler));
        let (reg, bit) = mask(irq);
        reg.clear(bit);
    })
}

/// Stops the line and forgets its handler.
pub fn ignore(irq: Irq) {
    critical_section::with(|cs| {
        let (reg, bit) = mask(irq);
        reg.set(bit);
        HANDLERS.borrow(cs)[irq as usize].set(None);
    })
}

/// Masks every line, and the controller itself: before another program starts.
pub fn mask_all() {
    R_INT_GMASK.write(1);
    R_INT_IRQMASK.write(!0);
    IRQMASK_LOW.write(!0);
    // The external lines off, their flags cleared
    R_INT_KECON.write(0x1C0);
}

/// Masks every line and lets the controller work. Once, at start.
pub fn reset_controller() {
    R_INT_GMASK.write(1);
    R_INT_IRQMASK.write(!0);
    IRQMASK_LOW.write(!0);
    R_INT_FIQMASK.write(0xF);
    R_INT_KECON.write(0);
    R_INT_GMASK.write(0);
}

/// Serves the lines that wait. For the exception vector only.
pub fn dispatch() {
    loop {
        let n = R_INT_IRQNUM.read() & 0x7F;
        if n == 0 {
            return;
        }
        let handler = critical_section::with(|cs| HANDLERS.borrow(cs).get(n as usize)?.get());
        match handler {
            Some(h) => h(),
            // Nobody asked for it: masked, or it would come back for ever
            None if n > 32 => R_INT_IRQMASK.set(1 << (64 - n.min(64))),
            None => IRQMASK_LOW.set(1 << (32 - n)),
        }
    }
}

const I: u32 = 0x80;

/// Lets interrupts reach the processor.
///
/// # Safety
/// Not inside a critical section. The exception vectors and their stacks must be ready.
pub unsafe fn enable() {
    cpu::set_mask(cpu::mask() & !I);
}
pub fn disable() {
    cpu::set_mask(cpu::mask() | I);
}
pub fn enabled() -> bool {
    cpu::mask() & I == 0
}

#[cfg(target_arch = "arm")]
mod cpu {
    use core::arch::asm;
    /// The mode and mask bits of the processor's status.
    #[inline(always)]
    pub fn mask() -> u32 {
        let v: u32;
        // SAFETY: only reads the status register
        unsafe { asm!("mrs {}, cpsr", out(reg) v, options(nomem, nostack, preserves_flags)) };
        v
    }
    #[inline(always)]
    pub fn set_mask(v: u32) {
        // SAFETY: callers change the interrupt bit alone. No `nomem`: memory accesses must not move across.
        unsafe { asm!("msr cpsr_c, {}", in(reg) v, options(nostack, preserves_flags)) };
    }
}
/// On the computer, for the tests.
#[cfg(not(target_arch = "arm"))]
mod cpu {
    pub fn mask() -> u32 {
        0x80
    }
    pub fn set_mask(_: u32) {}
}

#[cfg(all(target_arch = "arm", feature = "critical-section-impl"))]
mod section {
    use super::{cpu, I};
    struct Section;
    critical_section::set_impl!(Section);
    // SAFETY: one processor, and interrupts are masked until the outermost release
    unsafe impl critical_section::Impl for Section {
        unsafe fn acquire() -> u32 {
            let before = cpu::mask();
            cpu::set_mask(before | I);
            before & I
        }
        unsafe fn release(before: u32) {
            if before & I == 0 {
                cpu::set_mask(cpu::mask() & !I);
            }
        }
    }
}
