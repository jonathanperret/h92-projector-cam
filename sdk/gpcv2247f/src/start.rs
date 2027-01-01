//! The first steps of a program, and the last: to another one in the memory.
use crate::mem::TAIL;
use crate::{cache, clock, dma, interrupt, regs, system, time};

/// Priorities of the users of the memory, `R_MEM_M2_BUS_PRIORITY` on; the stock firmware skips the zeros.
const BUS_PRIORITY: [u8; 28] = [
    0x8f, 0xf, 0x8f, 1, 0xf, 0, 0, 0, 3, 1, 0x8f, 1, 0, 0, 0, 0x8f, 0x8f, 0x8f, 0x8f, 0x8f, 0, 0, 0, 0x8f, 0xbf, 0xbf,
    0xbf, 1,
];

/// Brings the chip to the state in which our programs work, from whatever ran before. Interrupts must be off.
/// The apps' own start (`../../h92/src/rt.rs`) does the same.
pub fn prepare() {
    // Off or at rest first: the stock firmware may have been running
    interrupt::reset_controller();
    dma::reset_all();
    time::stop_all();
    system::start_watchdog();
    // The supply, for when the power button is let go. The BootROM has done it; in the emulator an app starts without it
    regs::system::R_SYSTEM_POWER_CTRL0.set(1);
    clock::set_144_mhz();
    clock::enable_peripherals();
    for (n, p) in BUS_PRIORITY.iter().enumerate().filter(|(_, p)| **p != 0) {
        regs::mem::R_MEM_M2_BUS_PRIORITY.step(n, 4).write(*p as u32);
    }
    // Pin functions as in the stock firmware
    regs::gpio::R_FUNPOS0.write(0x100_0200);
    regs::gpio::R_FUNPOS1.write(0x40_0000);
    regs::gpio::R_GPIOCTRL.write(0);
    // Its output would hold a data line of the screen (`soc/uart.md`); the BootROM and the stock firmware leave it on
    regs::uart::CTRL.write(0);
    cache::enable();
}

core::arch::global_asm!(
    r#"
    .section .text.h92_mover, "ax"
    .arm
    .global h92_mover, h92_mover_end
@ r0 source, r1 target, r2 length, a multiple of 16; r3 entry. No stack; runs anywhere
h92_mover:
    msr cpsr_c, #0xd3
    mov r4, #0xff000000
    mov r5, #1
    str r5, [r4, #0x10]     @ R_CACHE_DRAIN_WRITE_BUFFER
    mov r6, #0
    str r6, [r4]            @ R_CACHE_CTRL: off
    mov r7, #0xd0000000
    mov r8, #0xa000
    orr r8, r8, #5
1:  ldmia r0!, {{r9-r12}}
    stmia r1!, {{r9-r12}}
    str r8, [r7, #0x2c]     @ R_SYSTEM_WATCHDOG_CLEAR
    subs r2, r2, #16
    bhi 1b
    str r5, [r4, #0x10]
    mov r5, #0x80000001     @ R_CACHE_INVALID_BANK: forget all, in the four ways
    mov r6, #4
2:  str r5, [r4, #0x18]
    add r5, r5, #4
    subs r6, r6, #1
    bne 2b
    bx  r3
h92_mover_end:
    "#
);
extern "C" {
    static h92_mover: [u32; TAIL];
    static h92_mover_end: u32;
}

/// Copies `length` bytes, a multiple of 16, from `image` to address 0 and starts them at `entry`.
///
/// # Safety
/// Nothing may work beside the processor any more. `image` must be above address 0, with [`TAIL`] words behind it.
pub unsafe fn jump(image: *mut u32, length: u32, entry: u32) -> ! {
    let mover = core::ptr::addr_of!(h92_mover).cast::<u32>();
    let words = core::ptr::addr_of!(h92_mover_end).offset_from(mover) as usize;
    assert!(words <= TAIL);
    let place = image.add(length as usize / 4);
    core::ptr::copy_nonoverlapping(mover, place, words);
    cache::invalidate(place, 4 * TAIL);
    let place: extern "C" fn(*const u32, u32, u32, u32) -> ! = core::mem::transmute(place);
    place(image, 0, length, entry)
}
