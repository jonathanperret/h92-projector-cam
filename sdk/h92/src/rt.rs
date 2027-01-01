//! From the first instruction to the app's `main`; exceptions; panics; the heap.
use crate::{exec, H92};
use core::alloc::{GlobalAlloc, Layout};
use core::arch::global_asm;
use core::cell::Cell;
use core::cell::RefCell;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::NonNull;
use critical_section::Mutex;
use gpcv2247f::{cache, clock, dma, interrupt, regs, system, time, usb, Peripherals};

// The image starts here: from the BootROM, or from the loader with the stock firmware's settings still in the chip.
global_asm!(
    r#"
    .section .vectors, "ax"
    .arm
    .global _vectors
_vectors:
    ldr pc, =_start
    ldr pc, =_undefined
    ldr pc, =_software
    ldr pc, =_prefetch
    ldr pc, =_data
    b   .
    ldr pc, =_irq
    b   .
    .ltorg

_start:
    msr cpsr_c, #0xd3
    mov r0, #0xff000000     @ cache off while the memory is prepared
    mov r1, #0
    str r1, [r0]
    ldr r0, =0xd0100038     @ no interrupt from the controller
    mov r1, #1
    str r1, [r0]
    msr cpsr_c, #0xd2
    ldr sp, =__stack_irq
    msr cpsr_c, #0xd7
    ldr sp, =__stack_fault
    msr cpsr_c, #0xdb
    ldr sp, =__stack_fault
    msr cpsr_c, #0xd1
    ldr sp, =__stack_fault
    msr cpsr_c, #0xd3
    ldr sp, =__stack
    ldr r0, =__bss_start
    ldr r1, =__bss_end
    mov r2, #0
1:  cmp r0, r1
    strlo r2, [r0], #4
    blo 1b
    ldr r0, ={main}
    mov lr, pc
    bx  r0
    b   .

_irq:
    sub lr, lr, #4
    push {{r0-r3, r12, lr}}
    ldr r0, ={irq}
    mov lr, pc
    bx  r0
    ldm sp!, {{r0-r3, r12, pc}}^

@ Faults: number and address go to `fault`, on the main stack
_undefined:
    sub r1, lr, #4
    mov r0, #0
    b   2f
_software:
    sub r1, lr, #4
    mov r0, #1
    b   2f
_prefetch:
    sub r1, lr, #4
    mov r0, #2
    b   2f
_data:
    sub r1, lr, #8
    mov r0, #3
2:  msr cpsr_c, #0xd3
    bic sp, sp, #7
    ldr r2, ={fault}
    bx  r2
    .ltorg
    "#,
    main = sym start,
    irq = sym irq,
    fault = sym fault,
);

/// For `tools/run_app.py`: this app brings up the link by itself, so the computer can end it
#[used]
#[link_section = ".h92.link"]
static LINK: [u8; 4] = *b"link";

/// The interrupt's part in Rust.
extern "C" fn irq() {
    interrupt::dispatch()
}

extern "C" fn fault(kind: u32, at: u32) -> ! {
    let what = ["undefined instruction", "software interrupt", "bad jump", "bad address"];
    panic!("{} at {at:#x}", what[kind as usize & 3])
}

/// The heap, which can grow at its end
struct Heap(Mutex<RefCell<linked_list_allocator::Heap>>);

impl Heap {
    fn with<R>(&self, f: impl FnOnce(&mut linked_list_allocator::Heap) -> R) -> R {
        critical_section::with(|cs| f(&mut self.0.borrow_ref_mut(cs)))
    }
    /// # Safety
    /// The memory is free, and stays the heap's. What was on the heap before is forgotten.
    unsafe fn init(&self, from: usize, size: usize) {
        self.with(|h| h.init(from as *mut u8, size))
    }
}
// SAFETY: the allocator's; interrupts are off while it works
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        self.with(|h| h.allocate_first_fit(layout))
            .map_or(core::ptr::null_mut(), NonNull::as_ptr)
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        self.with(|h| h.deallocate(NonNull::new_unchecked(p), layout))
    }
}

#[global_allocator]
static HEAP: Heap = Heap(Mutex::new(RefCell::new(linked_list_allocator::Heap::empty())));

extern "C" {
    static mut __heap_start: u8;
    static __image_end: u8;
    #[allow(improper_ctypes)] // Rust on both sides
    static H92_IS_HOME: bool;
    /// Defined by [`entry!`](crate::entry)
    #[allow(improper_ctypes)] // Rust on both sides
    fn h92_main(h: H92);
}

/// Priorities of the users of the memory, `R_MEM_M2_BUS_PRIORITY` on; the stock firmware skips the zeros.
const BUS_PRIORITY: [u8; 28] = [
    0x8f, 0xf, 0x8f, 1, 0xf, 0, 0, 0, 3, 1, 0x8f, 1, 0, 0, 0, 0x8f, 0x8f, 0x8f, 0x8f, 0x8f, 0, 0, 0, 0x8f, 0xbf, 0xbf,
    0xbf, 1,
];

extern "C" fn start() -> ! {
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
    cache::enable();
    // SAFETY: from there on the memory is free, but for what `exec` keeps at its end; once
    unsafe {
        let from = core::ptr::addr_of_mut!(__heap_start) as usize;
        let image_end = core::ptr::addr_of!(__image_end) as u32;
        let to = exec::begin(H92_IS_HOME, image_end, from as u32) as usize;
        HEAP.init(from, to - from);
    }
    time::start();
    // The computer must see that the stock firmware has gone
    usb::disconnect();
    time::on_tick(watch_power_button);
    // SAFETY: vectors, stacks and controller are ready
    unsafe { interrupt::enable() };
    let mut h = H92::new(Peripherals::take().expect("the peripherals are taken already"));
    // Every app can be watched and ended from the computer, a hung one too: nobody needs to be at the camera
    h.usb.connect();
    // SAFETY: `entry!` checks the function's type
    unsafe { h92_main(h) };
    exec::leave()
}

/// Bytes of the heap that are free.
pub fn heap_free() -> usize {
    HEAP.with(|h| h.free())
}

/// # Safety
/// So many bytes behind the heap are free, and stay the heap's.
pub(crate) unsafe fn extend_heap(by: usize) {
    HEAP.with(|h| h.extend(by))
}

/// Ticks of 10 ms that the power button has been held.
static HELD: Mutex<Cell<u16>> = Mutex::new(Cell::new(0));
/// False until the button is up: it is still held from the start.
static ARMED: Mutex<Cell<bool>> = Mutex::new(Cell::new(false));
const RESTART_AFTER: u16 = 300;

/// The way out of any app.
fn watch_power_button() {
    crate::usb::tick();
    crate::remote::tick();
    let power_button = system::power_button()
        || crate::remote::pressed(time::Instant::now()) & 1 << crate::buttons::Button::Power as u8 != 0;
    let restart = critical_section::with(|cs| {
        let (held, armed) = (HELD.borrow(cs), ARMED.borrow(cs));
        if !power_button {
            held.set(0);
            armed.set(true);
        } else if armed.get() {
            held.set(held.get() + 1);
        }
        held.get() >= RESTART_AFTER
    });
    if restart {
        // With nothing but the battery the button's hold keeps the supply: the stock firmware starts
        exec::leave()
    }
}

fn lamp_off() {
    crate::lamp::set(false)
}

/// The message goes to the serial port and to the screen; a button then ends the app.
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    use embedded_graphics::mono_font::{ascii::FONT_6X13, MonoTextStyle};
    use embedded_graphics::pixelcolor::Rgb565;
    use embedded_graphics::prelude::*;
    use embedded_graphics::text::Text;
    static AGAIN: Mutex<Cell<bool>> = Mutex::new(Cell::new(false));
    lamp_off();
    interrupt::disable();
    crate::println!("{info}");
    if critical_section::with(|cs| AGAIN.borrow(cs).replace(true) || LOADER.borrow(cs).get()) {
        // A panic within the panic, or in the loader, whose heap the drivers do not know: no drawing
        system::restart()
    }
    // SAFETY: the app does not run any more
    let mut h = H92::new(unsafe { Peripherals::steal() });
    let mut text = Wrapped::default();
    let _ = write!(text, "{info}\n\nPress a button to leave.");
    let _ = h.screen.clear(Rgb565::CSS_DARK_RED);
    let style = MonoTextStyle::new(&FONT_6X13, Rgb565::WHITE);
    let text = core::str::from_utf8(&text.bytes[..text.len]).unwrap_or("?");
    let _ = Text::new(text, Point::new(10, 20), style).draw(&mut h.screen);
    // The panel's refresh comes as an interrupt, and those are off
    h.screen.set_in_step(false);
    let _ = h.screen.show();
    let start = time::Instant::now();
    loop {
        system::feed_watchdog();
        // The computer cannot ask for it then
        if crate::usb::is_stuck() && start.elapsed() > time::Micros::from_secs(20) {
            crate::usb::leave_for_home()
        }
        if let Some(crate::buttons::Event::Pressed(_)) = h.buttons.poll() {
            exec::leave()
        }
        // The computer reads the message, or brings the loader; the interrupts would do it otherwise
        crate::usb::serve();
        crate::usb::tick();
        crate::remote::tick();
    }
}

/// A text in lines of 50 letters, without the heap.
struct Wrapped {
    bytes: [u8; 1024],
    len: usize,
    column: usize,
}
impl Default for Wrapped {
    fn default() -> Self {
        Wrapped {
            bytes: [0; 1024],
            len: 0,
            column: 0,
        }
    }
}
impl Write for Wrapped {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for b in s.bytes() {
            if self.column == 50 && b != b'\n' {
                self.put(b'\n')?;
            }
            self.put(if b == b'\n' || b.is_ascii_graphic() { b } else { b' ' })?;
        }
        Ok(())
    }
}
impl Wrapped {
    fn put(&mut self, b: u8) -> core::fmt::Result {
        *self.bytes.get_mut(self.len).ok_or(core::fmt::Error)? = b;
        self.len += 1;
        self.column = if b == b'\n' { 0 } else { self.column + 1 };
        Ok(())
    }
}

/// The stock firmware's image: where the BootROM finds it, and how long it is (`soc/boot.md`)
const FLASH: *const u32 = 0xB000_0000 as *const u32;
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
global_asm!(
    r#"
    .section .text.copy_and_start, "ax"
    .arm
    .global _copy_and_start
    .global _copy_and_start_end
_copy_and_start:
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
_copy_and_start_end:
    "#
);

/// Starts the stock firmware as if the power button were held. Returns if the flash does not hold it, whole and unlocked.
pub(crate) fn start_stock_firmware() {
    extern "C" {
        static _copy_and_start: [u32; 0];
        static _copy_and_start_end: [u32; 0];
    }
    // SAFETY: the flash is only read. Then nothing of the app runs any more: no interrupt, no DMA, no timer; the routine
    // is in memory that the image does not cover.
    unsafe {
        let image = FLASH.byte_add(IMAGE_AT);
        let holds = |at: usize, word: u32| image.byte_add(at).read_volatile() == word;
        if !holds(UNLOCKED.0, UNLOCKED.1) || !CHANGES.iter().all(|c| holds(c.0, c.1)) {
            return;
        }
        let mut crc = !0;
        for part in core::slice::from_raw_parts(image.cast::<u8>(), IMAGE_SIZE).chunks(0x1000) {
            system::feed_watchdog();
            crc = crate::usb::crc32(crc, part);
        }
        if !WHOLE.contains(&!crc) {
            return;
        }
        interrupt::disable();
        exec::stop_drivers();
        interrupt::reset_controller();
        dma::reset_all();
        time::stop_all();
        lamp_off();
        system::feed_watchdog();
        let code = core::ptr::addr_of!(_copy_and_start).cast::<u32>();
        let end = core::ptr::addr_of!(_copy_and_start_end).cast::<u32>();
        let size = end.offset_from(code) as usize;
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
        let start: extern "C" fn(*const u32, *const u32, *const Change, *const Change) -> ! =
            core::mem::transmute(HIGH);
        start(image, image.byte_add(IMAGE_SIZE), first, last)
    }
}

/// The H92 SDK's loader runs, and nothing of the app is left.
static LOADER: Mutex<Cell<bool>> = Mutex::new(Cell::new(false));

/// Starts the H92 SDK's loader in the place of the app, from wherever the app is, an interrupt included.
pub(crate) fn start_loader() -> ! {
    exec::quiet();
    lamp_off();
    // SAFETY: the app does not go on: the stack begins anew, in supervisor mode, interrupts off
    unsafe {
        core::arch::asm!(
            "msr cpsr_c, #0xd3",
            "ldr sp, =__stack",
            "bx {}",
            in(reg) loader as extern "C" fn() -> !,
            options(noreturn)
        )
    }
}
extern "C" fn loader() -> ! {
    critical_section::with(|cs| LOADER.borrow(cs).set(true));
    crate::usb::forget();
    crate::remote::forget();
    let to = exec::forget_drivers() as usize;
    // SAFETY: what was on the heap is not used any more: the drivers that kept something there are stopped, forgotten, and
    // without interrupts
    unsafe {
        let from = core::ptr::addr_of_mut!(__heap_start) as usize;
        HEAP.init(from, to - from);
    }
    interrupt::reset_controller();
    time::start();
    // SAFETY: as in `start`; the app that had the peripherals is gone
    unsafe {
        interrupt::enable();
        crate::usb::run_loader(Peripherals::steal())
    }
}

/// The BootROM's USB mode. The last picture stays on the screen.
pub(crate) fn download_mode() -> ! {
    exec::quiet();
    lamp_off();
    gpcv2247f::bootrom::usb_mode()
}
/// Where a trial stopped
#[derive(Clone, Copy, Debug)]
pub struct Stopped {
    /// [`gpcv2247f::bootrom::progress`]
    pub progress: u32,
    /// The instruction, and the link register of its mode
    pub at: u32,
    pub link: u32,
}
type Outcome = Result<gpcv2247f::bootrom::Rehearsal, Stopped>;

// A call that an interrupt can end. r0 the function, r1 what it gets, r2 where the stack pointer goes
global_asm!(
    r#"
    .section .text.call_that_can_end, "ax"
    .arm
    .global _call_that_can_end
    .global _end_call
_call_that_can_end:
    push {{r4-r11, lr}}
    str sp, [r2]
    mov r3, r0
    mov r0, r1
    mov lr, pc
    bx  r3
    pop {{r4-r11, lr}}
    bx  lr
@ From the interrupt: r0 the stack pointer kept. Back in supervisor mode, interrupts off
_end_call:
    msr cpsr_c, #0xd3
    mov sp, r0
    pop {{r4-r11, lr}}
    bx  lr
    "#
);
extern "C" {
    #[allow(improper_ctypes)] // Rust on both sides
    fn _call_that_can_end(f: extern "C" fn(*mut Trial), trial: *mut Trial, sp: *mut u32);
    fn _end_call(sp: u32) -> !;
    static __stack_irq: u32;
}
#[repr(C)]
struct Trial {
    seconds: u32,
    outcome: Option<Outcome>,
}
/// Of the trial that runs: its stack pointer, the last progress, for how many ticks, and where it stopped
static mut TRIAL_SP: u32 = 0;
static WATCHED: Mutex<Cell<(u32, u32)>> = Mutex::new(Cell::new((0, 0)));
static STOPPED: Mutex<Cell<Option<Stopped>>> = Mutex::new(Cell::new(None));
/// Ticks of 10 ms without progress
const STOPPED_AFTER: u32 = 300;

fn watch_trial() {
    let progress = gpcv2247f::bootrom::progress();
    let ticks = critical_section::with(|cs| {
        let watched = WATCHED.borrow(cs);
        let (before, ticks) = watched.get();
        let ticks = if before == progress { ticks + 1 } else { 0 };
        watched.set((progress, ticks));
        ticks
    });
    if ticks < STOPPED_AFTER {
        return;
    }
    let link: u32;
    // SAFETY: in the interrupt, whose entry has put the address to return to at the top of its stack. The trial is in supervisor
    // mode, and does not go on
    unsafe {
        let at = core::ptr::addr_of!(__stack_irq).sub(1).read_volatile();
        core::arch::asm!("msr cpsr_c, #0xd3", "mov {0}, lr", "msr cpsr_c, #0xd2", out(reg) link);
        critical_section::with(|cs| STOPPED.borrow(cs).set(Some(Stopped { progress, at, link })));
        _end_call(core::ptr::addr_of!(TRIAL_SP).read_volatile())
    }
}
extern "C" fn trial(t: *mut Trial) {
    let watch = || {
        critical_section::with(|cs| WATCHED.borrow(cs).set((0, 0)));
        time::on_tick(watch_trial);
        // For what no interrupt can end: an access that is never answered
        system::start_watchdog();
        interrupt::reset_controller();
        time::start();
        // SAFETY: as in `start`
        unsafe { interrupt::enable() }
    };
    // SAFETY: the caller's, which waits
    unsafe { (*t).outcome = Some(Ok(gpcv2247f::bootrom::rehearse((*t).seconds, watch))) }
}
/// See [`crate::usb::rehearse_download_mode`].
pub(crate) fn rehearse_download_mode(seconds: u32) -> Outcome {
    exec::quiet();
    let mut t = Trial { seconds, outcome: None };
    critical_section::with(|cs| STOPPED.borrow(cs).set(None));
    // SAFETY: nothing that the trial leaves behind has to be freed
    unsafe { _call_that_can_end(trial, &mut t, core::ptr::addr_of_mut!(TRIAL_SP)) };
    interrupt::disable();
    let stopped = critical_section::with(|cs| STOPPED.borrow(cs).take());
    if stopped.is_some() {
        // While it is on, no picture reaches the screen
        regs::uart::CTRL.write(0);
        let _ = gpcv2247f::bootrom::last_step();
    }
    system::start_watchdog();
    cache::enable();
    interrupt::reset_controller();
    time::on_tick(watch_power_button);
    time::start();
    // SAFETY: as in `start`
    unsafe { interrupt::enable() };
    match stopped {
        Some(s) => Err(s),
        // SAFETY: written by the trial, behind the compiler's back
        None => unsafe { core::ptr::addr_of!(t.outcome).read_volatile() }.expect("the trial has ended"),
    }
}
