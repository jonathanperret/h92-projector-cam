//! Starting another program from memory, and the way back.
//!
//! **A home** is a program that others come back to: the launcher, or whatever shows a menu of apps. It is declared with
//! `h92::entry!(main, home)`. At its start a copy of it goes to the end of the memory, before it has changed anything of
//! itself; the heaps of the home and of the apps that it starts end below that copy. When such an app ends, by
//! returning from `main`, by a key after a panic, or because the power key was held for 3 seconds, the copy starts,
//! as at the first time, and [`returned`] tells it so. The card is not needed for that.
//!
//! The projector stays as it is from the home to the app and back, but for one that a computer has switched on.
//!
//! An app that needs the copy's memory too can have it, if the home came from the flash: [`take_homes_memory`].
//!
//! Without a home, or when the copy is found damaged, the camera restarts with the program in its flash.
use crate::program::{Program, TAIL};
use core::cell::Cell;
use critical_section::Mutex;
use gpcv2247f::start::jump;
use gpcv2247f::{clock, display, dma, interrupt, mem, system, time};

/// The last bytes of the memory say where the home's copy is.
#[derive(Clone, Copy)]
#[repr(C)]
struct Record {
    magic: u32,
    /// The copy, and its length, a multiple of 16; [`TAIL`] words for [`jump`] follow
    start: u32,
    length: u32,
    sum: u32,
    /// For the home itself, when it comes back
    state: u32,
    phase: u32,
    unused: u32,
    /// Of the words before
    check: u32,
}
const MAGIC: u32 = u32::from_le_bytes(*b"H92h");
/// Set before a program is started, and cleared by it: what is left from long ago does not count
const GOING: u32 = u32::from_le_bytes(*b"go! ");
const BACK: u32 = u32::from_le_bytes(*b"back");
const RECORD: *mut Record = (mem::SDRAM_SIZE - size_of::<Record>() as u32) as *mut Record;
/// The heap that must be left to a program beside the copy
const LEAST_HEAP: u32 = 0x4_0000;

impl Record {
    fn check(&self) -> u32 {
        sum(&[self.magic, self.start, self.length, self.sum, self.state, self.phase])
    }
    /// The record, if it was written whole and tells of a place in the memory.
    fn read() -> Option<Record> {
        // SAFETY: the end of the memory is kept for the record; any bytes are one
        let r = unsafe { RECORD.read_volatile() };
        let end = r.start.checked_add(r.length)?;
        let good = r.magic == MAGIC
            && r.check == r.check()
            && (r.start | r.length).is_multiple_of(16)
            && end == RECORD as u32 - 4 * TAIL as u32;
        good.then_some(r)
    }
    fn write(mut self) {
        self.check = self.check();
        // SAFETY: as for `read`
        unsafe { RECORD.write_volatile(self) }
    }
    fn copy_is_whole(&self) -> bool {
        // SAFETY: `read` has checked the place, which nothing else uses
        let copy = unsafe { core::slice::from_raw_parts(self.start as *const u32, self.length as usize / 4) };
        sum(copy) == self.sum
    }
}

fn sum(d: &[u32]) -> u32 {
    d.iter().fold(MAGIC, |s, w| s.rotate_left(5).wrapping_add(*w))
}

static HOME: Mutex<Cell<Option<Record>>> = Mutex::new(Cell::new(None));
/// Where the flash has the home, once an app has taken the memory of the copy
static IN_FLASH: Mutex<Cell<Option<&'static [u8]>>> = Mutex::new(Cell::new(None));
static IS_HOME: Mutex<Cell<bool>> = Mutex::new(Cell::new(false));
static RETURNED: Mutex<Cell<Option<u32>>> = Mutex::new(Cell::new(None));
/// The program before this one was the home, or an app that has come back to it.
static GOES_ON: Mutex<Cell<bool>> = Mutex::new(Cell::new(false));
const HOOKS: usize = 4;
type Hook = Cell<Option<fn()>>;
static LEAVING: Mutex<[Hook; HOOKS]> = Mutex::new([const { Cell::new(None) }; HOOKS]);

/// At the very start, with nothing of the image changed: finds or makes the home. Gives the end of the heap.
///
/// # Safety
/// Once, before anything uses the heap. `image_end` and `heap_start` are the linker's.
pub(crate) unsafe fn begin(is_home: bool, image_end: u32, heap_start: u32) -> u32 {
    let found = Record::read();
    let phase = found.map_or(0, |r| r.phase);
    let length = image_end.next_multiple_of(16);
    let start = RECORD as u32 - 4 * TAIL as u32 - length.min(mem::SDRAM_SIZE / 2);
    let fits = |start| heap_start + LEAST_HEAP <= start;
    let home = if is_home {
        if let Some(r) = found.filter(|r| r.phase == BACK) {
            critical_section::with(|cs| RETURNED.borrow(cs).set(Some(r.state)));
        }
        fits(start).then(|| {
            // SAFETY: the image is below `heap_start`, the copy above
            let copy = unsafe {
                let copy = core::slice::from_raw_parts_mut(start as *mut u32, length as usize / 4);
                // From address 0, which is no address for Rust
                let mut from: u32 = 0;
                for to in copy.iter_mut() {
                    core::arch::asm!("ldr {to}, [{from}], #4", to = out(reg) *to, from = inout(reg) from);
                }
                let _ = from;
                copy
            };
            Record {
                magic: MAGIC,
                start,
                length,
                sum: sum(copy),
                state: 0,
                phase: 0,
                unused: 0,
                check: 0,
            }
        })
    } else {
        found.filter(|r| phase == GOING && fits(r.start) && r.copy_is_whole())
    };
    match home {
        Some(r) => Record { phase: 0, ..r }.write(),
        // SAFETY: as for `read`. No old record is believed later
        None => unsafe { (*RECORD).magic = 0 },
    }
    critical_section::with(|cs| {
        HOME.borrow(cs).set(home);
        IS_HOME.borrow(cs).set(is_home);
        GOES_ON.borrow(cs).set(phase == GOING || phase == BACK);
    });
    home.map_or(mem::SDRAM_SIZE, |r| r.start)
}

/// For a home: what it gave to [`start`] as `state`, if an app has ended and this is the way back from it.
pub fn returned() -> Option<u32> {
    critical_section::with(|cs| RETURNED.borrow(cs).get())
}
/// Whether [`leave`] goes back to a home; else it restarts the camera.
pub fn has_home() -> bool {
    critical_section::with(|cs| HOME.borrow(cs).get().is_some() && !IS_HOME.borrow(cs).get())
}

/// For an app that needs more memory: the home's copy goes, and the heap gets its place. Gives how many bytes that is; 0 if
/// nothing has changed, because there is no home, or because the flash does not hold the same program, byte for byte.
///
/// The app ends as before, and the home comes back as before: from the flash, which takes some 0.3 s longer. As long
/// does this call. An app that is started from this one cannot go back to the home: the camera restarts after it.
pub fn take_homes_memory(flash: &crate::flash::Flash) -> usize {
    let Some(home) = critical_section::with(|cs| HOME.borrow(cs).get()).filter(|_| has_home()) else {
        return 0;
    };
    if critical_section::with(|cs| IN_FLASH.borrow(cs).get().is_some()) {
        return 0;
    }
    // SAFETY: `begin` has found the copy there, and nothing changes it before the heap gets it, below
    let copy = unsafe { core::slice::from_raw_parts(home.start as *const u8, home.length as usize) };
    let programs = versions::Part::SLOTS.map(|s| versions::program(flash.contents(), s));
    let Some((_, there)) = programs.into_iter().flatten().find(|(_, p)| is_copy(copy, p)) else {
        return 0;
    };
    // SAFETY: apps do not write the flash's slots; it is there as long as the camera is on
    let there = unsafe { core::slice::from_raw_parts(there.as_ptr(), there.len()) };
    critical_section::with(|cs| IN_FLASH.borrow(cs).set(Some(there)));
    // SAFETY: the copy begins where the heap ends, and `leave` does not read it any more before it has written it anew
    unsafe { crate::rt::extend_heap(home.length as usize) };
    home.length as usize
}
/// Whether this is the copy of a program: its length is a multiple of 16, with zeros behind the program.
fn is_copy(copy: &[u8], program: &[u8]) -> bool {
    let Some((same, rest)) = copy.split_at_checked(program.len()) else {
        return false;
    };
    let pieces = same.chunks(0x4000).zip(program.chunks(0x4000));
    rest.len() < 16
        && rest.iter().all(|b| *b == 0)
        && pieces.into_iter().all(|(a, b)| {
            system::feed_watchdog();
            a == b
        })
}
/// Writes the home's copy again, from the flash. Nothing of the app may run any more.
fn bring_copy_back(home: &Record, program: &[u8]) {
    // SAFETY: the place was the copy's, and then the heap's, which nothing uses now
    let copy = unsafe { core::slice::from_raw_parts_mut(home.start as *mut u8, home.length as usize) };
    let (same, rest) = copy.split_at_mut(program.len());
    for (to, from) in same.chunks_mut(0x4000).zip(program.chunks(0x4000)) {
        system::feed_watchdog();
        to.copy_from_slice(from);
    }
    rest.fill(0);
}

/// Whether a program of this SDK ran just before, which leaves the screen set up.
pub(crate) fn goes_on() -> bool {
    critical_section::with(|cs| GOES_ON.borrow(cs).get())
}
/// Whether the projector is to be on from the start, as the program before left it.
pub(crate) fn lamp_at_start() -> bool {
    goes_on() && crate::lamp::is_on()
}

/// Calls `stop` before another program takes the memory over, with interrupts off. A driver whose peripheral writes to
/// the memory by itself must stop it there. DMA, sound and screen are stopped already.
pub fn before_leaving(stop: fn()) {
    critical_section::with(|cs| {
        let hooks = LEAVING.borrow(cs);
        let free = hooks
            .iter()
            .find(|h| h.get().is_none_or(|h| core::ptr::fn_addr_eq(h, stop)));
        free.expect("too many drivers").set(Some(stop))
    })
}

/// Starts another program in the place of this one. `state` comes back to a home by [`returned`].
pub fn start(program: Program, state: u32) -> ! {
    if let Some(home) = critical_section::with(|cs| HOME.borrow(cs).get()) {
        Record {
            state,
            phase: GOING,
            ..home
        }
        .write();
    }
    replace(program)
}

/// Starts another program for good: when it ends, the camera restarts, also if this one is a home.
pub fn replace(program: Program) -> ! {
    let Program { entry, mut image } = program;
    let length = 4 * (image.len() - TAIL);
    quiet();
    // SAFETY: the image and the room behind it are ours, on the heap and so above address 0, where they go
    unsafe { jump(image.as_mut_ptr(), length as u32, entry) }
}

/// Whether [`leave`] would find the home whole: the app may have written where it must not. This reads all of the copy, unless
/// it comes from the flash.
pub(crate) fn home_is_whole() -> bool {
    let (home, in_flash) = critical_section::with(|cs| (HOME.borrow(cs).get(), IN_FLASH.borrow(cs).get().is_some()));
    has_home() && (in_flash || home.is_some_and(|h| is_whole(&h)))
}
#[inline(never)] // two copies would be in every program
fn is_whole(home: &Record) -> bool {
    Record::read().is_some_and(|r| (r.start, r.sum) == (home.start, home.sum)) && home.copy_is_whole()
}

/// Ends the app: goes back to the home that it came from, or restarts the camera.
pub fn leave() -> ! {
    let home = critical_section::with(|cs| HOME.borrow(cs).get().filter(|_| !IS_HOME.borrow(cs).get()));
    quiet();
    if let (Some(home), Some(program)) = (&home, critical_section::with(|cs| IN_FLASH.borrow(cs).get())) {
        bring_copy_back(home, program);
    }
    // The app may have written where it must not
    let home = home.filter(is_whole);
    let Some(home) = home else { crate::restart() };
    let state = Record::read().map_or(0, |r| r.state);
    Record {
        state,
        phase: BACK,
        ..home
    }
    .write();
    // SAFETY: the copy and the room behind it are kept for this
    unsafe { jump(home.start as *mut u32, home.length, 0) }
}

/// Calls what [`before_leaving`] was given. With interrupts off.
pub(crate) fn stop_drivers() {
    for hook in critical_section::with(|cs| LEAVING.borrow(cs).each_ref().map(Cell::get))
        .into_iter()
        .flatten()
    {
        hook()
    }
}

/// For the loader: the drivers of the app before are gone, and what they kept on the heap too. Gives the end of the heap.
pub(crate) fn forget_drivers() -> u32 {
    critical_section::with(|cs| {
        LEAVING.borrow(cs).iter().for_each(|h| h.set(None));
        // In the place of a home, the loader goes back to it like an app
        IS_HOME.borrow(cs).set(false);
        HOME.borrow(cs).get().map_or(mem::SDRAM_SIZE, |r| r.start)
    })
}

/// Everything that could write to the memory, or make a noise, stops: the state in which the loader over USB starts an
/// app too.
pub(crate) fn quiet() {
    crate::sound::silence();
    crate::remote::lamp_off_if_ours();
    interrupt::disable();
    stop_drivers();
    display::finish();
    dma::reset_all();
    time::stop_all();
    // An app may have changed it: see `set_fast`
    clock::set_144_mhz();
    interrupt::mask_all();
    system::feed_watchdog();
}
