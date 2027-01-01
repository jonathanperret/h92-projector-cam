//! The stock firmware again, from a copy in the memory, as its disk and without a reset: the way that `h92::usb::restart_to_loader`
//! takes too (`../../h92/src/rt.rs`), seen to work on the camera from apps. The changes and the routine must be the same in both.
use crate::mem::FLASH;
use crate::{cache, system};

const IMAGE_AT: usize = 0x200;
const IMAGE_SIZE: usize = 0xB_5400;
/// A word changed in the copy of the image: its place, what the flash holds there, what the copy gets
#[repr(C)]
#[derive(Clone, Copy)]
struct Change(usize, u32, u32);
/// `notes/firmware.md`, "Restart with a computer on the cable"
const CHANGES: &[Change] = &[
    // Stay on as if the power button were held: the branch is always taken
    Change(0x2_02B0, 0x1A00_0005, 0xEA00_0005),
    // While USB is in use, the card's task leaves the card alone: it would mount it, and make folders, under the computer
    Change(0x2_45CC, 0x1A00_0002, 0x1A00_00FA),
    // The USB screen takes the webcam unless the card is ready (2). Here it waits for that, for 250 looks at most, some 7 s:
    // cmp r0, #2; addne r6, r6, #1; and on, in the place of the webcam's start: cmpne r6, #250; to the next look
    Change(0x2_A7E8, 0xE250_4002, 0xE350_0002),
    Change(0x2_A7EC, 0x13A0_4001, 0x1286_6001),
    Change(0x2_A7F0, 0xEA00_0018, 0xEA00_0032),
    Change(0x2_A8C0, 0xE3A0_1002, 0x1356_00FA),
    Change(0x2_A8C4, 0xE3A0_0002, 0x1AFF_FFC1),
    // mov r6, #0, as the screen expects; and to the choice made, r4, which is still 0
    Change(0x2_A8C8, 0xEBFF_DEF8, 0xE3A0_6000),
    Change(0x2_A8CC, 0xEB00_E446, 0xEAFF_FFE1),
    // Whatever the choice, the disk: no branch to the webcam. The disk finds by itself a card that comes later
    Change(0x2_A8B4, 0x1A00_0001, 0xE1A0_0000),
];
/// For an image that takes apps: the vendor commands that write are unlocked (`notes/firmware.md`)
const UNLOCKED: (usize, u32) = (0x1_0794, 0xE3A0_0002);
/// CRC-32 of the whole image with that change; the second, as `image.py` puts it beside our firmware
const WHOLE: [u32; 2] = [0xBA4D_CFC2, 0x46AD_DFB9];
/// For the routine that puts the image in place: near the end of the SDRAM, which neither the image nor its variables reach. Not in
/// the chip's own memory, where the variables of the BootROM are.
const HIGH: *mut u32 = 0x7F_0000 as *mut u32;

// Position-independent. r0 source, r1 end of the source, r2 the changes (`Change`), r3 their end
core::arch::global_asm!(
    r#"
    .section .text.h92_stock_copy, "ax"
    .arm
    .global h92_stock_copy
    .global h92_stock_copy_end
h92_stock_copy:
    mov r4, #0xff000000     @ cache off: the image must not meet old lines
    mov r5, #0
    str r5, [r4]
1:  ldmia r0!, {{r6-r9}}
    stmia r5!, {{r6-r9}}
    cmp r0, r1
    blo 1b
2:  ldmia r2!, {{r6-r8}}
    str r8, [r6]
    cmp r2, r3
    blo 2b
    mov r5, #1
    str r5, [r4, #0x10]     @ the write buffer is empty
    mov r5, #0
    bx  r5
h92_stock_copy_end:
    "#
);

/// Whether the flash holds it, whole and unlocked. Reads all of it. `crc`: the CRC-32 of these bytes, which may take long
pub fn is_there(crc: impl FnOnce(&[u8]) -> u32) -> bool {
    // SAFETY: the flash is only read
    let image = unsafe { core::slice::from_raw_parts(FLASH.byte_add(IMAGE_AT), IMAGE_SIZE) };
    let holds = |at: usize, word: u32| image[at..at + 4] == word.to_le_bytes();
    holds(UNLOCKED.0, UNLOCKED.1) && CHANGES.iter().all(|c| holds(c.0, c.1)) && WHOLE.contains(&crc(image))
}

/// Starts it as if the power button were held.
///
/// # Safety
/// It must be there ([`is_there`]), and nothing may work beside the processor any more: no interrupt, DMA or timer.
pub unsafe fn start() -> ! {
    extern "C" {
        static h92_stock_copy: [u32; 0];
        static h92_stock_copy_end: [u32; 0];
    }
    system::feed_watchdog();
    let code = core::ptr::addr_of!(h92_stock_copy).cast::<u32>();
    let size = core::ptr::addr_of!(h92_stock_copy_end).cast::<u32>().offset_from(code) as usize;
    for i in 0..size {
        HIGH.add(i).write_volatile(code.add(i).read_volatile());
    }
    let first = HIGH.add(size).cast::<Change>();
    let mut last = first;
    for c in CHANGES {
        last.write_volatile(*c);
        last = last.add(1);
    }
    cache::drain();
    let image = FLASH.byte_add(IMAGE_AT).cast::<u32>();
    let start: extern "C" fn(*const u32, *const u32, *const Change, *const Change) -> ! = core::mem::transmute(HIGH);
    start(image, image.byte_add(IMAGE_SIZE), first, last)
}
