//! The BootROM's USB mode, `1b3f:8006`, from a program (`soc/boot.md`, "Download mode from a program"), where
//! `tools/write_flash.py` repairs the flash. Nothing here writes the flash, needs memory from an allocator, or takes the
//! interrupts or the [`time`](crate::time) to be running: the first stage uses it too.
//!
//! It relies on nothing that the BootROM's own start may have left: the chip's internal RAM, the transceiver and the controller of
//! USB, the timer, the serial port and the stacks are all set up anew. The BootROM waits without a limit for the serial port, for
//! the end of the controller's reset and for its queue to be empty, so all three are seen to first.
use crate::regs::usb::*;
use crate::regs::{system::*, uart};
use crate::{cache, interrupt, system, usb};
use core::cell::Cell;
use critical_section::Mutex;

/// What the BootROM's start writes first (`0x64` to `0xE8`): the codecs, scalers and image converter, the display, the card
/// controllers and SPI0 off, the four DMA channels reset
const START: [(u32, u32); 15] = [
    (0xD070_23C0, 0),
    (0xD040_23C0, 0),
    (0xD130_0000, 0),
    (0xD140_0000, 0),
    (0xD050_0240, 0),
    (0xD050_0244, 0),
    (0xC01B_0000, 0),
    (0xD030_0000, 0x200),
    (0xD030_0040, 0x200),
    (0xD030_0080, 0x200),
    (0xD030_00C0, 0x200),
    (0xC009_0000, 0),
    (0xC025_0018, 0),
    (0xC026_0018, 0),
    (0xD050_0140, 0),
];
const IMAGE_CONVERTER: u32 = 0xC024_0010;

/// Its variables: first values, where they go, their size; then zeros up to `END`
const FIRST_VALUES: *const u32 = 0xF000_4910 as *const u32;
const VARIABLES: *mut u32 = 0xF800_0000 as *mut u32;
const WITH_VALUES: usize = 0xE8 / 4;
const END: usize = 0xA04 / 4;
/// A quarter of the processor's clock at power-on: for the serial port's speed (`0x3B4C`)
const CLOCK: (usize, u32) = (0xA00 / 4, 0x0337_F980);

// Its functions; the lowest bit is for Thumb state
const START_TIMER: u32 = 0xF000_24C1;
const TICKS: u32 = 0xF000_24E9;
const DELAY: u32 = 0xF000_2503;
const USB_START: u32 = 0xF000_3647;
/// The three of the mode's loop, `0x37A8` to `0x37B4`
const USB_FLAGS: u32 = 0xF000_30BD;
const USB_COMMANDS: u32 = 0xF000_0E11;
const USB_WAS_RESET: u32 = 0xF000_085B;
/// The kind of USB mode: a disk
const DISK: u32 = 0x11;
const SOFT_RESET: u32 = 1 << 18;

/// # Safety
/// `at` must be a function of the BootROM that takes up to one number.
unsafe fn call(at: u32, x: u32) -> u32 {
    // SAFETY: the caller's; they keep to the ordinary calling convention
    unsafe { core::mem::transmute::<usize, extern "C" fn(u32) -> u32>(at as usize)(x) }
}
fn write(at: u32, v: u32) {
    // SAFETY: registers that the BootROM's start writes with nothing else set up
    unsafe { (at as *mut u32).write_volatile(v) }
}

/// Words of the BootROM's variables that a program or the hardware has changed since: how many, and where the first is. For an
/// image that came from the flash, all from `0x1F0` to `0x9FF` are 0 at first.
pub fn changed_variables() -> (usize, Option<u32>) {
    let words = (0x1F0 / 4..0xA00 / 4).map(|i| (i, unsafe { VARIABLES.add(i).read_volatile() }));
    let mut changed = words.filter(|(_, w)| *w != 0).map(|(i, _)| 0xF800_0000 + 4 * i as u32);
    let first = changed.next();
    (first.map_or(0, |_| 1 + changed.count()), first)
}

/// What [`rehearse`] and the jump found on the way
#[derive(Clone, Copy, Debug, Default)]
struct Ready {
    reset_done: bool,
    serial_sends: bool,
    watchdog: u32,
}

/// Where a trial is, for the one who watches it from an interrupt: it changes at each step, and at each turn of the loop
static PROGRESS: Mutex<Cell<u32>> = Mutex::new(Cell::new(0));
/// The same for after a restart, in a part of the SDRAM that the stock firmware leaves alone: a mark, then the step
const LAST_STEP: *mut u32 = 0x7E_0000 as *mut u32;
const MARK: u32 = 0x5354_4550;

/// See [`rehearse`]: the step in the upper half, the turns of the loop in the lower one.
pub fn progress() -> u32 {
    critical_section::with(|cs| PROGRESS.borrow(cs).get())
}
fn step(n: u32) {
    critical_section::with(|cs| PROGRESS.borrow(cs).set(n << 16));
    // SAFETY: in a trial only, whose program leaves this memory free
    unsafe {
        LAST_STEP.write_volatile(MARK);
        LAST_STEP.add(1).write_volatile(n);
    }
    cache::drain();
}
/// The step at which a trial before the last restart stopped, if it did not end. Forgets it.
pub fn last_step() -> Option<u32> {
    // SAFETY: only read, and written if it is ours
    unsafe {
        let there = LAST_STEP.read_volatile() == MARK;
        let n = LAST_STEP.add(1).read_volatile();
        there.then(|| LAST_STEP.write_volatile(0)).map(|_| n)
    }
}

/// All but the jump. `watch` is called once everything is off, `step` before each part.
fn prepare(watch: impl FnOnce(), step: fn(u32)) -> Ready {
    interrupt::disable();
    interrupt::mask_all();
    // Nothing feeds it there. Off as our programs do it, then 0 as the BootROM's start does
    system::feed_watchdog();
    system::stop_watchdog();
    R_SYSTEM_WATCHDOG_CTRL.write(0);
    let watchdog = R_SYSTEM_WATCHDOG_CTRL.read();
    watch();
    step(1);
    START.iter().for_each(|(at, v)| write(*at, *v));
    write(IMAGE_CONVERTER, 0);
    // SAFETY: both need nothing but the timer's registers
    // The BootROM takes the timer for four times slower than it is at our clock
    let wait = |ms: u32| unsafe { call(DELAY, 4 * ms) };
    step(2);
    unsafe { call(START_TIMER, 0) };
    wait(1);
    step(3);
    // The BootROM prints, and waits while the transmitter is full. If ours takes the bytes, it stays as it is; if not, off, as at the
    // BootROM's own start
    uart::CTRL.write(0);
    uart::BAUD_RATE.write(crate::clock::cpu_hz() / 115_200);
    uart::CTRL.write(0x1060);
    let serial_sends = (0..40).all(|_| {
        let free = (0..5).any(|_| {
            let free = !uart::STATUS.any(1 << 5);
            if !free {
                wait(1);
            }
            free
        });
        uart::DATA.write(b'\r' as u32);
        free
    });
    if !serial_sends {
        uart::CTRL.write(0);
    }
    // Off the bus, for long enough that the computer sees it
    step(4);
    usb::let_go();
    step(5);
    wait(250);
    // The BootROM finds the transceiver on, and does not wait for it: the stock firmware gives it 10 ms. Else the controller
    // could be reset without its clock
    step(6);
    usb::transceiver_on();
    wait(20);
    step(7);
    usb::leave_to_bootrom();
    RUDCCS_UDC.set(SOFT_RESET);
    let reset_done = (0..50).any(|_| {
        wait(1);
        !RUDCCS_UDC.any(SOFT_RESET)
    });
    step(8);
    cache::disable();
    // SAFETY: internal RAM, which only the BootROM uses
    unsafe {
        for i in 0..END {
            let v = if i < WITH_VALUES {
                FIRST_VALUES.add(i).read_volatile()
            } else {
                0
            };
            VARIABLES.add(i).write_volatile(v);
        }
        VARIABLES.add(CLOCK.0).write_volatile(CLOCK.1);
    }
    Ready {
        reset_done,
        serial_sends,
        watchdog,
    }
}

/// Leaves for the USB mode as the BootROM's start does by the straps (`0x3A54`): it stays there, whatever the flash holds. The
/// way out is to switch the camera off. The SDRAM stays as it is, at address 0 too.
pub fn usb_mode() -> ! {
    prepare(|| (), |_| ());
    // SAFETY: nothing of the program goes on. The stacks are those of the BootROM's start (`0x138` to `0x1AC`)
    unsafe {
        core::arch::asm!(
            "msr cpsr_c, #0xd2",
            "ldr sp, =0xf8000b04",
            "msr cpsr_c, #0xd1",
            "ldr sp, =0xf8000b24",
            "msr cpsr_c, #0xd7",
            "ldr sp, =0xf8000b44",
            "msr cpsr_c, #0xdb",
            "ldr sp, =0xf8000b64",
            "msr cpsr_c, #0xdf",
            "ldr sp, =0xf8000b84",
            "msr cpsr_c, #0xd3",
            "ldr sp, =0xf8000f84",
            "mov r0, #0x11",
            "mov r1, #1",
            "ldr r2, =0xf00037e7",
            "mov lr, pc",
            "bx r2",
            "2: b 2b",
            options(noreturn)
        )
    }
}

/// What [`rehearse`] saw
#[derive(Clone, Copy, Debug, Default)]
pub struct Rehearsal {
    /// The controller ended its reset before the BootROM's own set-up
    pub reset_done: bool,
    /// The serial port took all the bytes of a trial
    pub serial_sends: bool,
    /// `R_SYSTEM_WATCHDOG_CTRL` after it was stopped: bit 15 must be 0
    pub watchdog: u32,
    /// All the flags of `rDLCIF_UDLC` that came: 0 the computer's reset, 2 a set-up packet, 18 the configuration set
    pub flags: u32,
    /// The BootROM's own note that the computer has reset the bus
    pub was_reset: bool,
    /// `rSYS_CTRL_NEW`, `rUDCCS_UDC`, `rUDLC_SET0`, `rUDLC_SET1`, `rUDC_STATUS` after its set-up
    pub registers: [u32; 5],
    /// Turns of the loop
    pub turns: u32,
}

/// The same mode with its loop here instead of in the BootROM: for so many seconds, after which the camera leaves the bus and the
/// program goes on. For trials: the computer can use it like the real one. The caller has to start the interrupts and the time
/// anew. In supervisor mode only.
///
/// `watch` is called when interrupts and watchdog are off. It may start them again, to look at [`progress`]: some parts can wait
/// for ever.
pub fn rehearse(seconds: u32, watch: impl FnOnce()) -> Rehearsal {
    // SAFETY: registers that can be read; put back at the end
    let old = START.map(|(at, _)| unsafe { (at as *const u32).read_volatile() });
    let converter = unsafe { (IMAGE_CONVERTER as *const u32).read_volatile() };
    let ready = prepare(watch, step);
    let mut r = Rehearsal {
        reset_done: ready.reset_done,
        serial_sends: ready.serial_sends,
        watchdog: ready.watchdog,
        ..Rehearsal::default()
    };
    // Ticks of the timer in a second
    let per_second = crate::clock::cpu_hz() / 256;
    // SAFETY: the BootROM's functions, in its own order, all set up for them
    unsafe {
        step(9);
        call(USB_START, DISK);
        step(10);
        r.registers = [R_SYSTEM_MIPI_CTRL, RUDCCS_UDC, RUDLC_SET0, RUDLC_SET1, RUDC_STATUS].map(|r| r.read());
        let mut before = call(TICKS, 0);
        let mut ticks = 0;
        while ticks < seconds * per_second {
            // Should it not be off after all, the trial goes on; the real mode would not
            system::feed_watchdog();
            r.flags |= RDLCIF_UDLC.read();
            call(USB_FLAGS, 0);
            call(USB_COMMANDS, 0);
            r.was_reset |= call(USB_WAS_RESET, 0) != 0;
            let now = call(TICKS, 0);
            ticks += now.wrapping_sub(before) & 0xFFFF;
            before = now;
            r.turns += 1;
            critical_section::with(|cs| PROGRESS.borrow(cs).set(10 << 16 | r.turns & 0xFFFF));
        }
    }
    step(11);
    usb::let_go();
    let _ = last_step();
    for ((at, _), v) in START.iter().zip(old) {
        // The DMA channels stay reset
        if at >> 16 != 0xD030 {
            write(*at, v);
        }
    }
    write(IMAGE_CONVERTER, converter);
    // While it is on, no picture reaches the screen (`soc/uart.md`)
    uart::CTRL.write(0);
    r
}
